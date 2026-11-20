//! Cài `CloudSink` bằng bản giả: nhận envelope, nhớ lại, loại trùng theo `id`, và có thể giả lập lỗi.
//!
//! Dùng để chạy relay outbox khi server thật chưa có. Khi có server thật, thay bằng bản gửi HTTP kèm `Idempotency-Key`; cách phân loại lỗi giữ nguyên:
//! `Timeout`, `Unavailable` (5xx, mất mạng) là tạm thời thử lại được, `Rejected` (4xx) là từ chối hẳn.

use std::collections::{HashSet, VecDeque};
use std::sync::Mutex;

use station_core::{ErrorKind, PortError, PortResult};
use station_ports::cloud_sink::{CloudSink, Envelope};

#[derive(Default)]
struct Inner {
    received: Vec<Envelope>,
    seen_ids: HashSet<String>,
    /// Các lỗi sẽ trả cho các lần `publish` kế tiếp (theo thứ tự).
    planned_failures: VecDeque<ErrorKind>,
}

/// Cloud giả nhận dữ liệu đi.
#[derive(Default)]
pub struct MockCloudSink {
    inner: Mutex<Inner>,
}

impl MockCloudSink {
    /// Cloud giả luôn nhận được.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Các `publish` kế tiếp sẽ lỗi với loại `kind`, `times` lần liên tiếp (rồi trở lại bình thường).
    pub fn fail_next(&self, times: usize, kind: ErrorKind) {
        if let Ok(mut inner) = self.inner.lock() {
            inner
                .planned_failures
                .extend(std::iter::repeat_n(kind, times));
        }
    }

    /// Các envelope đã nhận (không trùng), theo thứ tự đến.
    #[must_use]
    pub fn received(&self) -> Vec<Envelope> {
        self.inner
            .lock()
            .map(|inner| inner.received.clone())
            .unwrap_or_default()
    }
}

impl CloudSink for MockCloudSink {
    fn publish(&self, envelope: &Envelope) -> PortResult<()> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| PortError::internal("cloud giả bị hỏng (mutex)"))?;
        if let Some(kind) = inner.planned_failures.pop_front() {
            return Err(PortError::new(kind, format!("lỗi giả lập {kind:?}")));
        }
        // Gửi lại cùng `id` thì coi như đã nhận (phía nhận loại trùng), không lưu thêm.
        if inner.seen_ids.insert(envelope.id.clone()) {
            inner.received.push(envelope.clone());
        }
        Ok(())
    }
}
