//! Unit test của port `Clock`: đồng hồ giả để điều khiển thời gian từng bước, không `sleep`.

use std::sync::atomic::{AtomicU64, Ordering};

use super::*;

/// Đồng hồ giả: chỉ nhúc nhích khi test bảo.
struct FakeClock {
    now_ms: AtomicU64,
}

impl FakeClock {
    fn advance(&self, ms: u64) {
        self.now_ms.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Clock for FakeClock {
    fn now(&self) -> TimeMs {
        TimeMs(self.now_ms.load(Ordering::SeqCst))
    }
}

/// thời gian chỉ đổi khi test cho đổi
#[test]
fn time_moves_only_when_the_test_advances_it() {
    let clock = FakeClock {
        now_ms: AtomicU64::new(1_000),
    };
    let port: &dyn Clock = &clock;

    assert_eq!(port.now(), TimeMs(1_000));
    assert_eq!(port.now(), TimeMs(1_000), "không tự trôi");

    clock.advance(60_000);

    assert_eq!(port.now(), TimeMs(61_000));
}
