//! `SystemClock`: cài `Clock` bằng đồng hồ hệ thống. Nơi duy nhất của dịch vụ chạm đồng hồ thật; mọi thứ khác nhận thời gian qua port `Clock`.

use std::time::{SystemTime, UNIX_EPOCH};

use station_core::TimeMs;
use station_ports::clock::Clock;

/// Đồng hồ thật (mili giây từ 1970, UTC).
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> TimeMs {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| {
                u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
            });
        TimeMs(millis)
    }
}
