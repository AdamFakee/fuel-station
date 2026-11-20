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
use crate::http::{Body, Http, HttpMethod, HttpRequest};

/// Số byte mỗi khung G.711 µ-law 8 kHz trong 20 ms.
pub(crate) const FRAME_BYTES: usize = 160;
/// Khoảng cách giữa hai khung.
pub(crate) const FRAME_INTERVAL: DurationMs = DurationMs(20);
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
        const LOUD: i16 = 12_000;
        let beep = |hz: u32, ms: u32| tone(hz, ms, LOUD);
        let gap = |ms: u32| silence(ms);
        Some(match prompt {
            // Một tiếng cao: sẵn sàng.
            Prompt::Ready => beep(1_000, 300),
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
        })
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

        check(
            "open",
            http.send(&put("open", Body::Empty, control_timeout))?
                .status,
        )?;
        let streamed = http.send(&put(
            "audioData",
            Body::Paced {
                content_type: "application/octet-stream".to_string(),
                data: audio,
                chunk: FRAME_BYTES,
                interval: FRAME_INTERVAL,
            },
            // Đủ thời gian cho cả đoạn phát cộng độ trễ mạng.
            DurationMs(duration_ms + 10_000),
        ));
        // Luôn đóng kênh, dù gửi âm thanh có lỗi hay không.
        let closed = http.send(&put("close", Body::Empty, control_timeout));

        check("audioData", streamed?.status)?;
        check("close", closed?.status)
    }
}
