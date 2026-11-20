//! Unit test của `adapter-hikvision`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.
//!
//! Test chia theo phần, mỗi phần một file trong `tests/`. Không có máy chấm công thật trong lúc viết, nên phần chạm mạng
//! ([`crate::UreqHttp`]) chỉ được biên dịch, và các test cần máy thật nằm cuối file này với `#[ignore = "hardware"]`.

mod alert_stream;
mod announcer;
mod digest;
mod event_mapper;
mod g711;
mod pacing;
mod terminal_admin;

use std::collections::VecDeque;
use std::sync::Mutex;

use station_core::{DurationMs, PortError, PortResult};

use crate::{Http, HttpRequest, HttpResponse};

/// Máy chấm công giả: ghi lại mọi yêu cầu, trả phản hồi xếp sẵn (hết thì trả `200 OK`).
#[derive(Default)]
pub(crate) struct FakeHttp {
    pub(crate) requests: Mutex<Vec<HttpRequest>>,
    responses: Mutex<VecDeque<PortResult<HttpResponse>>>,
}

impl FakeHttp {
    /// Xếp thêm một phản hồi cho lần gọi kế tiếp.
    pub(crate) fn queue(&self, response: PortResult<HttpResponse>) {
        self.responses.lock().unwrap().push_back(response);
    }

    pub(crate) fn queue_status(&self, status: u16, body: &str) {
        self.queue(Ok(HttpResponse {
            status,
            body: body.as_bytes().to_vec(),
        }));
    }

    /// Các yêu cầu đã nhận, rút gọn thành (phương thức, đường dẫn).
    pub(crate) fn calls(&self) -> Vec<(String, String)> {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .map(|r| (format!("{:?}", r.method), r.path.clone()))
            .collect()
    }

    pub(crate) fn request(&self, index: usize) -> HttpRequest {
        self.requests.lock().unwrap()[index].clone()
    }
}

impl Http for FakeHttp {
    fn send(&self, request: &HttpRequest) -> PortResult<HttpResponse> {
        self.requests.lock().unwrap().push(request.clone());
        self.responses
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| {
                Ok(HttpResponse {
                    status: 200,
                    body: br#"{"statusCode":1,"statusString":"OK"}"#.to_vec(),
                })
            })
    }
}

pub(crate) fn unavailable() -> PortError {
    PortError::unavailable("mất kết nối")
}

pub(crate) const fn ms(value: u64) -> DurationMs {
    DurationMs(value)
}

// ---- cần thiết bị thật --------------------------------------------------------------------------------

/// cần thiết bị thật
#[test]
#[ignore = "hardware"]
fn hardware_alert_stream_receives_event_when_face_scanned() {
    panic!("cần máy chấm công thật: quét mặt rồi kiểm tra nhận được IdentityEvent");
}

/// cần thiết bị thật
#[test]
#[ignore = "hardware"]
fn hardware_two_way_audio_plays_beep() {
    panic!("cần máy chấm công thật: phát tiếng bíp và nghe bằng tai");
}
