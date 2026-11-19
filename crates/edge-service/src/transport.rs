//! Lớp vận chuyển byte. Tách thành `trait` để thay bản giả lập bằng cổng serial thật
//! mà không phải sửa các lớp phía trên.

use std::sync::{Arc, Mutex};

use montech_sim::SimPump;

#[derive(Debug, thiserror::Error)]
pub enum TransportError {
    #[error("hết thời gian chờ phản hồi")]
    Timeout,
    #[error("lỗi I/O: {0}")]
    Io(String),
}

/// Gửi một khung, chờ một khung trả lời (RS-485 half-duplex: hỏi rồi mới đáp).
#[allow(async_fn_in_trait)]
pub trait Transport {
    async fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, TransportError>;
}

/// Nối thẳng tới `SimPump` trong bộ nhớ.
pub struct SimTransport {
    pump: Arc<Mutex<SimPump>>,
}

impl SimTransport {
    pub fn new(pump: Arc<Mutex<SimPump>>) -> Self {
        Self { pump }
    }
}

impl Transport for SimTransport {
    async fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, TransportError> {
        // Khoá chỉ giữ trong hàm này, không `.await` khi đang giữ khoá.
        let mut pump = self
            .pump
            .lock()
            .map_err(|_| TransportError::Io("mutex bị poisoned".into()))?;
        pump.handle(request).ok_or(TransportError::Timeout)
    }
}
