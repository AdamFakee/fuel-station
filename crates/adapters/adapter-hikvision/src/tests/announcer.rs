//! Test phát âm thanh: đúng thứ tự mở, gửi, đóng; đúng khung và nhịp; luôn đóng kênh.

use std::collections::HashMap;
use std::sync::Arc;

use station_core::{ErrorKind, PumpId, RejectReason};
use station_ports::announcer::{Announcer, Prompt};

use super::{FakeHttp, unavailable};
use crate::{BeepAudio, Body, HikvisionAnnouncer, Http, PromptAudio};

fn announcer_with(http: &Arc<FakeHttp>, audio: Arc<dyn PromptAudio>) -> HikvisionAnnouncer {
    let mut pumps: HashMap<PumpId, Arc<dyn Http>> = HashMap::new();
    pumps.insert(PumpId(1), Arc::clone(http) as Arc<dyn Http>);
    HikvisionAnnouncer::new(pumps, audio)
}

fn announcer(http: &Arc<FakeHttp>) -> HikvisionAnnouncer {
    announcer_with(http, Arc::new(BeepAudio))
}

const OPEN: &str = "/ISAPI/System/TwoWayAudio/channels/1/open";
const AUDIO: &str = "/ISAPI/System/TwoWayAudio/channels/1/audioData";
const CLOSE: &str = "/ISAPI/System/TwoWayAudio/channels/1/close";

fn paths(http: &FakeHttp) -> Vec<String> {
    http.calls().into_iter().map(|(_, path)| path).collect()
}

/// một lần phát: mở kênh, gửi âm thanh, đóng kênh, theo đúng thứ tự
#[test]
fn announce_opens_streams_and_closes_the_channel_in_order() {
    let http = Arc::new(FakeHttp::default());

    announcer(&http)
        .announce(PumpId(1), Prompt::Ready)
        .expect("không lỗi");

    assert_eq!(paths(&http), vec![OPEN, AUDIO, CLOSE]);
}

/// âm thanh gửi theo khung 160 byte mỗi 20 ms (G.711 µ-law 8 kHz), đủ cả đoạn, thời gian chờ đủ cho cả đoạn phát
#[test]
fn audio_is_sent_as_160_byte_frames_every_20_ms() {
    let http = Arc::new(FakeHttp::default());

    announcer(&http)
        .announce(PumpId(1), Prompt::Ready)
        .expect("không lỗi");

    let request = http.request(1);
    let Body::Paced {
        data,
        chunk,
        interval,
        ..
    } = request.body
    else {
        panic!("phải gửi theo nhịp");
    };
    assert_eq!((chunk, interval.0), (160, 20));
    assert_eq!(data.len(), 16_000, "800 ms đệm + 1200 ms bíp ở 8 kHz");
    assert!(
        request.timeout.0 >= 2_000 + 3_000,
        "thời gian chờ phải bao phủ đoạn phát"
    );
}

/// gửi âm thanh lỗi thì vẫn đóng kênh (không kẹt kênh), và lỗi gốc được báo
#[test]
fn the_channel_is_closed_even_when_streaming_fails() {
    let http = Arc::new(FakeHttp::default());
    http.queue_status(200, "{}"); // open
    http.queue(Err(unavailable())); // audioData
    http.queue_status(200, "{}"); // close

    let error = announcer(&http)
        .announce(PumpId(1), Prompt::Ready)
        .expect_err("gửi lỗi");

    assert!(error.is_retryable());
    assert_eq!(paths(&http), vec![OPEN, AUDIO, CLOSE]);
}

/// mở kênh bị từ chối thì dừng, không gửi âm thanh
#[test]
fn a_rejected_open_stops_before_streaming() {
    let http = Arc::new(FakeHttp::default());
    http.queue_status(403, "");

    let error = announcer(&http)
        .announce(PumpId(1), Prompt::Ready)
        .expect_err("bị từ chối");

    assert_eq!(error.kind(), ErrorKind::Rejected);
    assert_eq!(paths(&http), vec![OPEN]);
}

/// trụ không có máy chấm công thì `NotFound`
#[test]
fn an_unknown_pump_is_not_found() {
    let http = Arc::new(FakeHttp::default());

    let error = announcer(&http)
        .announce(PumpId(9), Prompt::Ready)
        .expect_err("không có trụ");

    assert_eq!(error.kind(), ErrorKind::NotFound);
    assert!(http.calls().is_empty());
}

/// thông báo không có âm thanh thì không gửi gì
#[test]
fn a_prompt_without_audio_sends_nothing() {
    struct NoAudio;
    impl PromptAudio for NoAudio {
        fn audio(&self, _prompt: Prompt) -> Option<Vec<u8>> {
            None
        }
    }
    let http = Arc::new(FakeHttp::default());

    announcer_with(&http, Arc::new(NoAudio))
        .announce(PumpId(1), Prompt::Locked)
        .expect("không lỗi");

    assert!(http.calls().is_empty());
}

/// mỗi kiểu thông báo một âm riêng (phân biệt được bằng tai), độ dài chia hết cho khung 160 byte hoặc ít nhất không rỗng
#[test]
fn every_prompt_has_its_own_non_empty_beep_pattern() {
    let prompts = [
        Prompt::Ready,
        Prompt::RemindToStart,
        Prompt::Locked,
        Prompt::Timeout,
        Prompt::Error,
        Prompt::Rejected(RejectReason::Unknown),
    ];

    let sounds: Vec<Vec<u8>> = prompts
        .iter()
        .map(|p| BeepAudio.audio(*p).expect("có âm thanh"))
        .collect();

    assert!(sounds.iter().all(|s| !s.is_empty()));
    for (i, a) in sounds.iter().enumerate() {
        for b in &sounds[i + 1..] {
            assert_ne!(a, b, "hai thông báo khác nhau không được trùng âm");
        }
    }
}

/// âm thanh rỗng
struct EmptyAudio;

impl PromptAudio for EmptyAudio {
    fn audio(&self, _prompt: Prompt) -> Option<Vec<u8>> {
        Some(Vec::new())
    }
}

/// `audioData` là kết nối giữ liên tục: máy không trả lời sau khi gửi đủ thời lượng thì vẫn coi là đã phát (và vẫn đóng kênh)
#[test]
fn no_reply_after_the_whole_audio_was_sent_counts_as_played() {
    let http = Arc::new(FakeHttp::default());
    http.queue_status(200, "{}"); // open
    http.queue(Err(unavailable())); // audioData: máy không trả lời
    http.queue_status(200, "{}"); // close

    announcer_with(&http, Arc::new(EmptyAudio))
        .announce(PumpId(1), Prompt::Ready)
        .expect("coi như đã phát");

    assert_eq!(paths(&http), vec![OPEN, AUDIO, CLOSE]);
}

/// máy trả `sessionId` khi mở kênh thì `audioData` và `close` phải kèm `?sessionId=` (đúng như máy thật yêu cầu)
#[test]
fn the_session_id_from_open_is_sent_with_audio_and_close() {
    let http = Arc::new(FakeHttp::default());
    http.queue_status(
        200,
        r#"<?xml version="1.0"?><TwoWayAudioSession version="2.0"><sessionId>abc123XYZ</sessionId></TwoWayAudioSession>"#,
    );
    http.queue_status(200, "");
    http.queue_status(200, "");

    announcer(&http)
        .announce(PumpId(1), Prompt::Ready)
        .expect("không lỗi");

    assert_eq!(
        paths(&http),
        vec![
            OPEN.to_string(),
            format!("{AUDIO}?sessionId=abc123XYZ"),
            format!("{CLOSE}?sessionId=abc123XYZ"),
        ]
    );
}
