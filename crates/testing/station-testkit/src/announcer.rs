//! `RecordingAnnouncer`: ghi lại các thông báo đã được yêu cầu phát, để test kiểm tra.

use std::sync::{Arc, Mutex};

use station_core::{PortError, PortResult, PumpId};
use station_ports::announcer::{Announcer, Prompt};

#[derive(Default)]
struct Inner {
    calls: Vec<(PumpId, Prompt)>,
    offline: bool,
}

/// Bộ phát thông báo giả. Bản sao dùng chung cùng nhật ký.
#[derive(Clone, Default)]
pub struct RecordingAnnouncer {
    inner: Arc<Mutex<Inner>>,
}

impl RecordingAnnouncer {
    /// Bộ phát mới, chưa ghi gì.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Mọi lần gọi (trụ, thông báo) theo thứ tự.
    #[must_use]
    pub fn calls(&self) -> Vec<(PumpId, Prompt)> {
        self.lock().calls.clone()
    }

    /// Chỉ các thông báo của một trụ.
    #[must_use]
    pub fn prompts_for(&self, pump: PumpId) -> Vec<Prompt> {
        self.lock()
            .calls
            .iter()
            .filter(|(id, _)| *id == pump)
            .map(|(_, prompt)| *prompt)
            .collect()
    }

    /// Giả lập máy chấm công tắt: `announce` trả lỗi (và vẫn không ghi).
    pub fn set_offline(&self, offline: bool) {
        self.lock().offline = offline;
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl Announcer for RecordingAnnouncer {
    fn announce(&self, pump: PumpId, prompt: Prompt) -> PortResult<()> {
        let mut inner = self.lock();
        if inner.offline {
            return Err(PortError::unavailable("máy chấm công tắt (giả)"));
        }
        inner.calls.push((pump, prompt));
        Ok(())
    }
}
