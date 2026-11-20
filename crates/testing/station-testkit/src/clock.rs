//! `ManualClock`: đồng hồ tua bằng tay. Thời gian chỉ đổi khi test bảo, nên test không cần `sleep` và luôn xác định.
//!
//! Bản sao (`clone`) dùng chung cùng một mốc thời gian: đưa một bản cho hệ thống chạy, giữ một bản để test tua.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use station_core::{DurationMs, TimeMs};
use station_ports::clock::Clock;

/// Đồng hồ giả. Mọi bản sao thấy cùng một thời gian.
#[derive(Debug, Clone, Default)]
pub struct ManualClock {
    now_ms: Arc<AtomicU64>,
}

impl ManualClock {
    /// Đồng hồ bắt đầu ở mốc `start_ms` (mili giây).
    #[must_use]
    pub fn new(start_ms: u64) -> Self {
        Self {
            now_ms: Arc::new(AtomicU64::new(start_ms)),
        }
    }

    /// Tua tới `delta`.
    pub fn advance(&self, delta: DurationMs) {
        self.now_ms.fetch_add(delta.0, Ordering::SeqCst);
    }

    /// Đặt thẳng một mốc.
    pub fn set(&self, time: TimeMs) {
        self.now_ms.store(time.0, Ordering::SeqCst);
    }
}

impl Clock for ManualClock {
    fn now(&self) -> TimeMs {
        TimeMs(self.now_ms.load(Ordering::SeqCst))
    }
}
