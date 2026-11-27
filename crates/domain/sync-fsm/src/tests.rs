//! Unit test của `sync-fsm`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

use super::*;

/// Chính sách dùng cho test: chu kỳ 60 s; lỗi chờ 1 s, 2 s, 4 s rồi tối đa 4 s.
fn policy() -> SyncPolicy {
    SyncPolicy {
        interval: DurationMs(60_000),
        base_backoff: DurationMs(1_000),
        max_backoff: DurationMs(4_000),
    }
}

fn at(ms: u64) -> TimeMs {
    TimeMs(ms)
}

fn fsm_pulling() -> SyncFsm {
    let mut fsm = SyncFsm::new(policy());
    let _ = fsm.handle(Event::Tick(at(0)));
    assert_eq!(*fsm.state(), State::Pulling { attempt: 0 });
    fsm
}

/// Idle + Tick thì Pulling, Effect::Pull
#[test]
fn tick_starts_pull_when_idle() {
    let mut fsm = SyncFsm::new(policy());

    assert_eq!(fsm.handle(Event::Tick(at(0))), vec![Effect::Pull]);
    assert_eq!(*fsm.state(), State::Pulling { attempt: 0 });
}

/// kéo xong thì chỉ kéo lại khi đến hạn chu kỳ sau
#[test]
fn synced_waits_for_the_next_interval_before_pulling_again() {
    let mut fsm = fsm_pulling();
    assert_eq!(
        fsm.handle(Event::Pulled { at: at(1_000) }),
        vec![Effect::RecordSynced]
    );

    assert!(fsm.handle(Event::Tick(at(60_999))).is_empty());
    assert_eq!(fsm.handle(Event::Tick(at(61_000))), vec![Effect::Pull]);
}

/// lỗi thì thời gian chờ tăng gấp đôi
#[test]
fn a_failed_pull_is_retried_with_growing_backoff() {
    let mut fsm = fsm_pulling();

    let effects = fsm.handle(Event::PullFailed { at: at(10_000) });
    assert_eq!(
        effects,
        vec![Effect::ScheduleRetry {
            attempt: 1,
            retry_at: at(11_000)
        }]
    );
    assert!(fsm.handle(Event::Tick(at(10_999))).is_empty());
    assert_eq!(fsm.handle(Event::Tick(at(11_000))), vec![Effect::Pull]);

    let effects = fsm.handle(Event::PullFailed { at: at(11_000) });
    assert_eq!(
        effects,
        vec![Effect::ScheduleRetry {
            attempt: 2,
            retry_at: at(13_000)
        }]
    );
}

/// thời gian chờ không vượt max_backoff, số lần rất lớn cũng không tràn số
#[test]
fn backoff_doubles_each_time_but_never_exceeds_the_cap() {
    let policy = policy();
    let delays: Vec<u64> = (1..=6).map(|n| backoff_delay(&policy, n).0).collect();

    assert_eq!(delays, vec![1_000, 2_000, 4_000, 4_000, 4_000, 4_000]);
    assert_eq!(backoff_delay(&policy, u32::MAX), DurationMs(4_000));
}

/// lỗi bao nhiêu lần cũng không bỏ: vẫn thử lại
#[test]
fn the_pull_never_gives_up() {
    let mut fsm = fsm_pulling();
    let mut now = 0;
    for _ in 0..1_000 {
        let _ = fsm.handle(Event::PullFailed { at: at(now) });
        now += 4_000;
        assert_eq!(fsm.handle(Event::Tick(at(now))), vec![Effect::Pull]);
    }
}

/// thành công thì lần lỗi sau đếm lại từ đầu
#[test]
fn success_resets_the_failure_count() {
    let mut fsm = fsm_pulling();
    let _ = fsm.handle(Event::PullFailed { at: at(0) });
    let _ = fsm.handle(Event::Tick(at(1_000)));
    let _ = fsm.handle(Event::Pulled { at: at(1_000) });
    let _ = fsm.handle(Event::Tick(at(61_000)));

    let effects = fsm.handle(Event::PullFailed { at: at(61_000) });

    assert_eq!(
        effects,
        vec![Effect::ScheduleRetry {
            attempt: 1,
            retry_at: at(62_000)
        }]
    );
}

/// SyncNow khi đang chờ (đã đồng bộ hoặc đang lùi lịch) thì kéo ngay
#[test]
fn sync_now_pulls_immediately() {
    let mut synced = fsm_pulling();
    let _ = synced.handle(Event::Pulled { at: at(1_000) });
    assert_eq!(synced.handle(Event::SyncNow), vec![Effect::Pull]);

    let mut failed = fsm_pulling();
    let _ = failed.handle(Event::PullFailed { at: at(10) });
    assert_eq!(failed.handle(Event::SyncNow), vec![Effect::Pull]);
}

/// đang kéo thì Tick và SyncNow không kéo thêm lần nữa
#[test]
fn tick_and_sync_now_while_pulling_do_nothing() {
    let mut fsm = fsm_pulling();

    assert!(fsm.handle(Event::Tick(at(1))).is_empty());
    assert!(fsm.handle(Event::SyncNow).is_empty());
    assert_eq!(*fsm.state(), State::Pulling { attempt: 0 });
}

/// kết quả đến muộn thì bỏ qua
#[test]
fn late_results_are_ignored() {
    let mut idle = SyncFsm::new(policy());
    assert!(idle.handle(Event::Pulled { at: at(5) }).is_empty());
    assert!(idle.handle(Event::PullFailed { at: at(5) }).is_empty());
    assert_eq!(*idle.state(), State::Idle);
}

/// chính sách mặc định: 60 giây một lần, lùi lịch tối đa 60 giây
#[test]
fn the_default_policy_pulls_every_minute() {
    let policy = SyncPolicy::default();

    assert_eq!(policy.interval, DurationMs::from_secs(60));
    assert_eq!(backoff_delay(&policy, 20), DurationMs::from_secs(60));
}
