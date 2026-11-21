//! Cài `Announcer`: phát tiếng báo ra loa của máy chấm công bằng TwoWayAudio.
//!
//! Luồng một lần phát (kênh âm thanh số 1):
//! 1. `PUT /ISAPI/System/TwoWayAudio/channels/1/open`
//! 2. `PUT /ISAPI/System/TwoWayAudio/channels/1/audioData`: gửi G.711 µ-law 8 kHz, **từng khung 160 byte mỗi 20 ms đúng thời gian thực** (xem [`crate::pacing`])
//! 3. `PUT /ISAPI/System/TwoWayAudio/channels/1/close` (luôn gọi, kể cả khi bước 2 lỗi, để không kẹt kênh)
//!
//! Âm thanh do [`PromptAudio`] cấp. Bản mặc định [`BeepAudio`] chỉ bíp theo từng kiểu thông báo (chưa có giọng nói); muốn giọng nói thì cài một
//! `PromptAudio` đọc tệp âm thanh đã ghi sẵn.

use std::collections::HashMap;
use std::sync::Arc;

use station_core::{DurationMs, PortError, PortResult, PumpId};
use station_ports::announcer::{Announcer, Prompt};

use crate::g711::{SAMPLE_RATE, silence, tone};
use crate::http::{Body, Http, HttpMethod, HttpRequest, HttpResponse};

/// Số byte mỗi khung G.711 µ-law 8 kHz trong 20 ms.
pub(crate) const FRAME_BYTES: usize = 160;
/// Khoảng cách giữa hai khung.
pub(crate) const FRAME_INTERVAL: DurationMs = DurationMs(20);
/// Khoảng lặng đệm đầu mỗi đoạn âm thanh (ms).
const LEAD_IN_MS: u32 = 800;
/// Thời gian chờ thêm phản hồi sau khi gửi hết âm thanh (máy có thể không trả lời).
const AUDIO_REPLY_GRACE_MS: u64 = 3_000;
const CHANNEL: &str = "/ISAPI/System/TwoWayAudio/channels/1";

/// Nguồn âm thanh cho từng thông báo.
pub trait PromptAudio: Send + Sync {
    /// Âm thanh G.711 µ-law 8 kHz của `prompt`. `None` nghĩa là thông báo này không phát gì.
    fn audio(&self, prompt: Prompt) -> Option<Vec<u8>>;
}

/// Mỗi thông báo một kiểu bíp riêng (để phân biệt bằng tai, chưa có giọng nói).
pub struct BeepAudio;

impl PromptAudio for BeepAudio {
    fn audio(&self, prompt: Prompt) -> Option<Vec<u8>> {
        const LOUD: i16 = 30_000;
        let beep = |hz: u32, ms: u32| tone(hz, ms, LOUD);
        let gap = |ms: u32| silence(ms);
        let body = match prompt {
            // Một tiếng cao: sẵn sàng.
            Prompt::Ready => beep(1_000, 1_200),
            // Hai tiếng ngắn: nhắc bóp cò.
            Prompt::RemindToStart => [beep(800, 120), gap(100), beep(800, 120)].concat(),
            // Một tiếng thấp ngắn: đã khóa.
            Prompt::Locked => beep(500, 200),
            // Ba tiếng: hết giờ.
            Prompt::Timeout => [
                beep(600, 150),
                gap(100),
                beep(600, 150),
                gap(100),
                beep(600, 150),
            ]
            .concat(),
            // Một tiếng trầm dài: sự cố.
            Prompt::Error => beep(300, 800),
            // Hai tiếng trầm: bị từ chối.
            Prompt::Rejected(_) => [beep(400, 250), gap(120), beep(400, 250)].concat(),
        };
        // Mạch loa của máy cần thời gian khởi động: đoạn đầu luồng bị nuốt, nên đệm khoảng lặng trước tiếng bíp.
        Some([silence(LEAD_IN_MS), body].concat())
    }
}

/// Phát thông báo ra loa của các máy chấm công, mỗi trụ một máy.
pub struct HikvisionAnnouncer {
    /// Máy chấm công của từng trụ.
    pumps: HashMap<PumpId, Arc<dyn Http>>,
    audio: Arc<dyn PromptAudio>,
}

impl HikvisionAnnouncer {
    /// `pumps`: kết nối tới máy chấm công của từng trụ.
    pub fn new(pumps: HashMap<PumpId, Arc<dyn Http>>, audio: Arc<dyn PromptAudio>) -> Self {
        Self { pumps, audio }
    }
}

fn put(path: &str, body: Body, timeout: DurationMs) -> HttpRequest {
    HttpRequest {
        method: HttpMethod::Put,
        path: format!("{CHANNEL}/{path}"),
        body,
        timeout,
    }
}

/// `?sessionId=...` lấy từ phản hồi `open` (XML `<sessionId>...</sessionId>`); không có thì rỗng.
fn session_query(open_body: &[u8]) -> String {
    let text = String::from_utf8_lossy(open_body);
    let id = text
        .split_once("<sessionId>")
        .and_then(|(_, rest)| rest.split_once("</sessionId>"))
        .map(|(id, _)| id.trim())
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()));
    id.map_or_else(String::new, |id| format!("?sessionId={id}"))
}

/// Mã hóa lỗi HTTP của một bước thành `PortError`.
fn check(step: &str, status: u16) -> PortResult<()> {
    match status {
        200..=299 => Ok(()),
        500..=599 => Err(PortError::unavailable(format!(
            "máy chấm công lỗi {status} ở bước {step} của TwoWayAudio"
        ))),
        _ => Err(PortError::rejected(format!(
            "máy chấm công từ chối bước {step} của TwoWayAudio (HTTP {status})"
        ))),
    }
}

impl Announcer for HikvisionAnnouncer {
    fn announce(&self, pump: PumpId, prompt: Prompt) -> PortResult<()> {
        let http = self.pumps.get(&pump).ok_or_else(|| {
            PortError::not_found(format!("không có máy chấm công cho trụ {}", pump.0))
        })?;
        let Some(audio) = self.audio.audio(prompt) else {
            return Ok(()); // thông báo này không có âm thanh
        };

        let duration_ms = u64::try_from(audio.len()).unwrap_or(0) * 1000 / u64::from(SAMPLE_RATE);
        let control_timeout = DurationMs(10_000);

        let opened = http.send(&put("open", Body::Empty, control_timeout))?;
        check("open", opened.status)?;
        // Máy trả `sessionId` khi mở kênh; `audioData` và `close` phải kèm nó (đã kiểm chứng trên DS-K1T342MFWX-E1).
        let query = session_query(&opened.body);

        let started = std::time::Instant::now();
        let streamed = http.send(&put(
            &format!("audioData{query}"),
            Body::Paced {
                content_type: "application/octet-stream".to_string(),
                data: audio,
                chunk: FRAME_BYTES,
                interval: FRAME_INTERVAL,
            },
            // Đủ thời gian phát cộng độ trễ mạng.
            DurationMs(duration_ms + AUDIO_REPLY_GRACE_MS),
        ));
        // Theo tài liệu ISAPI, `audioData` là kết nối giữ liên tục (không có Content-Length): máy có thể KHÔNG trả lời
        // cho tới khi đóng kênh. Nên nếu đã gửi đủ thời lượng âm thanh rồi mới hết thời gian chờ phản hồi, coi như đã phát.
        let streamed = match streamed {
            Err(_) if started.elapsed().as_millis() >= u128::from(duration_ms) => {
                Ok(HttpResponse {
                    status: 200,
                    body: Vec::new(),
                })
            }
            other => other,
        };
        // Luôn đóng kênh, dù gửi âm thanh có lỗi hay không.
        let closed = http.send(&put(&format!("close{query}"), Body::Empty, control_timeout));

        check("audioData", streamed?.status)?;
        check("close", closed?.status)
    }
}
