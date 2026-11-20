//! Unit test của `sync-fsm`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

use super::*;

/// Chính sách dùng cho test: chu kỳ 60 s; lỗi chờ 1 s, 2 s, 4 s (tối đa 4 s); lỗi lần thứ 4 thì `Dead`.
fn policy() -> SyncPolicy {
    SyncPolicy {
        interval: DurationMs(60_000),
        base_backoff: DurationMs(1_000),
        max_backoff: DurationMs(4_000),
        max_attempts: 4,
    }
}

fn at(ms: u64) -> TimeMs {
    TimeMs(ms)
}

/// Máy ở trạng thái `Pushing` (đã kéo xong, chưa đẩy lần nào).
fn fsm_pushing() -> SyncFsm {
    let mut fsm = SyncFsm::new(policy());
    let _ = fsm.handle(Event::Tick(at(0)));
    let _ = fsm.handle(Event::Pulled);
    assert_eq!(*fsm.state(), State::Pushing { attempt: 0 });
    fsm
}

// ---- bắt đầu chu kỳ ----------------------------------------------------------------------------

/// Idle + Tick đến hạn thì Pulling, Effect::Pull
#[test]
fn tick_starts_pull_when_idle() {
    let mut fsm = SyncFsm::new(policy());

    let effects = fsm.handle(Event::Tick(at(0)));

    assert_eq!(*fsm.state(), State::Pulling { attempt: 0 });
    assert_eq!(effects, vec![Effect::Pull]);
}

/// có thay đổi thì lập kế hoạch rồi Pushing
#[test]
fn pulled_changes_lead_to_pushing() {
    let mut fsm = SyncFsm::new(policy());
    let _ = fsm.handle(Event::Tick(at(0)));

    let effects = fsm.handle(Event::Pulled);

    assert_eq!(*fsm.state(), State::Pushing { attempt: 0 });
    assert_eq!(effects, vec![Effect::Push]);
}

/// đã đồng bộ thì đến hạn chu kỳ sau mới kéo lại, chưa đến hạn thì không
#[test]
fn synced_waits_for_next_interval_before_pulling_again() {
    let mut fsm = fsm_pushing();
    let _ = fsm.handle(Event::Applied { at: at(1_000) }); // hẹn 61_000

    // Chưa đến hạn: không làm gì
    assert!(fsm.handle(Event::Tick(at(60_999))).is_empty());
    assert_eq!(
        *fsm.state(),
        State::Synced {
            next_pull_at: at(61_000)
        }
    );

    // Đúng mốc hẹn: kéo
    let effects = fsm.handle(Event::Tick(at(61_000)));
    assert_eq!(effects, vec![Effect::Pull]);
    assert_eq!(*fsm.state(), State::Pulling { attempt: 0 });
}

// ---- đẩy thành công ----------------------------------------------------------------------------

/// đẩy xong thì Synced
#[test]
fn apply_success_moves_to_synced() {
    let mut fsm = fsm_pushing();

    let effects = fsm.handle(Event::Applied { at: at(5_000) });

    assert_eq!(
        *fsm.state(),
        State::Synced {
            next_pull_at: at(65_000)
        }
    );
    assert_eq!(effects, vec![Effect::RecordSynced]);
}

// ---- lỗi và thử lại ----------------------------------------------------------------------------

/// lỗi thì lùi lịch, thời gian chờ tăng dần
#[test]
fn apply_failure_schedules_retry_with_growing_backoff() {
    let mut fsm = fsm_pushing();

    // Lần lỗi 1 lúc 10_000: chờ 1 s
    let effects = fsm.handle(Event::ApplyFailed { at: at(10_000) });
    assert_eq!(
        effects,
        vec![Effect::ScheduleRetry {
            stage: Stage::Push,
            attempt: 1,
            retry_at: at(11_000)
        }]
    );

    // Đến hạn thử lại, lỗi lần 2 lúc 11_000: chờ 2 s
    let _ = fsm.handle(Event::Tick(at(11_000)));
    let effects = fsm.handle(Event::ApplyFailed { at: at(11_000) });
    assert_eq!(
        effects,
        vec![Effect::ScheduleRetry {
            stage: Stage::Push,
            attempt: 2,
            retry_at: at(13_000)
        }]
    );

    // Lỗi lần 3 lúc 13_000: chờ 4 s
    let _ = fsm.handle(Event::Tick(at(13_000)));
    let effects = fsm.handle(Event::ApplyFailed { at: at(13_000) });
    assert_eq!(
        effects,
        vec![Effect::ScheduleRetry {
            stage: Stage::Push,
            attempt: 3,
            retry_at: at(17_000)
        }]
    );
}

/// thời gian chờ không vượt max_backoff
#[test]
fn backoff_doubles_each_time_but_never_exceeds_the_cap() {
    let policy = policy(); // base 1 s, max 4 s
    let delays: Vec<u64> = (1..=6).map(|n| backoff_delay(&policy, n).0).collect();

    assert_eq!(delays, vec![1_000, 2_000, 4_000, 4_000, 4_000, 4_000]);
    // Số lần rất lớn cũng không tràn số
    assert_eq!(backoff_delay(&policy, u32::MAX), DurationMs(4_000));
}

/// đến hạn thì thử lại
#[test]
fn retry_when_due_goes_back_to_pushing() {
    let mut fsm = fsm_pushing();
    let _ = fsm.handle(Event::ApplyFailed { at: at(10_000) }); // thử lại lúc 11_000

    // Chưa đến hạn: nằm yên ở Failed
    assert!(fsm.handle(Event::Tick(at(10_999))).is_empty());
    assert_eq!(
        *fsm.state(),
        State::Failed {
            stage: Stage::Push,
            attempt: 1,
            retry_at: at(11_000)
        }
    );

    // Đúng hạn: Pushing lại, giữ số lần đã lỗi
    let effects = fsm.handle(Event::Tick(at(11_000)));
    assert_eq!(effects, vec![Effect::Push]);
    assert_eq!(*fsm.state(), State::Pushing { attempt: 1 });
}

/// kéo lỗi thì thử lại đúng bước kéo (vd lần chạy đầu chưa có mạng)
#[test]
fn pull_failure_retries_the_pull_stage() {
    let mut fsm = SyncFsm::new(policy());
    let _ = fsm.handle(Event::Tick(at(0)));

    let effects = fsm.handle(Event::PullFailed { at: at(100) });
    assert_eq!(
        effects,
        vec![Effect::ScheduleRetry {
            stage: Stage::Pull,
            attempt: 1,
            retry_at: at(1_100)
        }]
    );

    let effects = fsm.handle(Event::Tick(at(1_100)));
    assert_eq!(effects, vec![Effect::Pull]);
    assert_eq!(*fsm.state(), State::Pulling { attempt: 1 });
}

/// quá số lần thì cảnh báo, không tự bỏ
#[test]
fn gives_up_to_dead_after_max_attempts() {
    // Given: max_attempts = 4; lỗi liên tiếp ở bước đẩy
    let mut fsm = fsm_pushing();
    let mut now = 10_000;
    for _ in 1..=3 {
        let _ = fsm.handle(Event::ApplyFailed { at: at(now) });
        now += 10_000;
        let _ = fsm.handle(Event::Tick(at(now))); // đến hạn, thử lại
    }

    // When: lần lỗi thứ 4
    let effects = fsm.handle(Event::ApplyFailed { at: at(now) });

    // Then: Dead + cảnh báo
    assert_eq!(*fsm.state(), State::Dead { stage: Stage::Push });
    assert_eq!(
        effects,
        vec![Effect::GiveUp {
            stage: Stage::Push,
            attempts: 4
        }]
    );

    // Dead không tự thử lại, dù Tick bao lâu
    assert!(fsm.handle(Event::Tick(at(now + 86_400_000))).is_empty());
    assert_eq!(*fsm.state(), State::Dead { stage: Stage::Push });
}

/// người vận hành gửi lại thì chạy lại từ đầu chu kỳ
#[test]
fn sync_now_revives_a_dead_machine() {
    let mut fsm = SyncFsm::new(SyncPolicy {
        max_attempts: 1,
        ..policy()
    });
    let _ = fsm.handle(Event::Tick(at(0)));
    let _ = fsm.handle(Event::PullFailed { at: at(10) });
    assert_eq!(*fsm.state(), State::Dead { stage: Stage::Pull });

    let effects = fsm.handle(Event::SyncNow);

    assert_eq!(effects, vec![Effect::Pull]);
    assert_eq!(*fsm.state(), State::Pulling { attempt: 0 });
}

/// thành công thì chu kỳ sau đếm lại từ 0 (lỗi cũ không cộng dồn)
#[test]
fn success_resets_the_failure_count_for_the_next_cycle() {
    let mut fsm = fsm_pushing();
    let _ = fsm.handle(Event::ApplyFailed { at: at(10_000) });
    let _ = fsm.handle(Event::Tick(at(11_000)));
    let _ = fsm.handle(Event::Applied { at: at(12_000) }); // thành công sau 1 lần lỗi

    let _ = fsm.handle(Event::Tick(at(72_000))); // chu kỳ mới
    assert_eq!(*fsm.state(), State::Pulling { attempt: 0 });
    let _ = fsm.handle(Event::Pulled);
    assert_eq!(*fsm.state(), State::Pushing { attempt: 0 });
}

// ---- không sinh việc thừa ----------------------------------------------------------------------

/// đang đẩy thì Tick không sinh việc mới
#[test]
fn tick_while_pushing_does_nothing() {
    let mut fsm = fsm_pushing();

    let effects = fsm.handle(Event::Tick(at(999_999)));

    assert!(effects.is_empty());
    assert_eq!(*fsm.state(), State::Pushing { attempt: 0 });
}

/// đang kéo thì Tick và SyncNow không kéo thêm lần nữa
#[test]
fn tick_and_sync_now_while_pulling_do_nothing() {
    let mut fsm = SyncFsm::new(policy());
    let _ = fsm.handle(Event::Tick(at(0)));

    assert!(fsm.handle(Event::Tick(at(1))).is_empty());
    assert!(fsm.handle(Event::SyncNow).is_empty());
    assert_eq!(*fsm.state(), State::Pulling { attempt: 0 });
}

/// SyncNow khi đang rảnh thì chạy ngay, không đợi hẹn
#[test]
fn sync_now_while_synced_starts_a_cycle_immediately() {
    let mut fsm = fsm_pushing();
    let _ = fsm.handle(Event::Applied { at: at(1_000) });

    let effects = fsm.handle(Event::SyncNow);

    assert_eq!(effects, vec![Effect::Pull]);
    assert_eq!(*fsm.state(), State::Pulling { attempt: 0 });
}

/// kết quả của bước khác hoặc của chu kỳ cũ đến muộn thì bỏ qua, không đổi trạng thái
#[test]
fn late_or_mismatched_results_are_ignored() {
    // Applied đến khi đang kéo
    let mut pulling = SyncFsm::new(policy());
    let _ = pulling.handle(Event::Tick(at(0)));
    assert!(pulling.handle(Event::Applied { at: at(5) }).is_empty());
    assert_eq!(*pulling.state(), State::Pulling { attempt: 0 });

    // Pulled đến khi đang đẩy
    let mut pushing = fsm_pushing();
    assert!(pushing.handle(Event::Pulled).is_empty());
    assert_eq!(*pushing.state(), State::Pushing { attempt: 0 });

    // Mọi kết quả đến khi Idle
    let mut idle = SyncFsm::new(policy());
    assert!(idle.handle(Event::Pulled).is_empty());
    assert!(idle.handle(Event::ApplyFailed { at: at(5) }).is_empty());
    assert_eq!(*idle.state(), State::Idle);
}

// ---- trọn một chu kỳ ---------------------------------------------------------------------------

/// một chu kỳ đủ: kéo, đẩy, xong, hẹn chu kỳ sau
#[test]
fn full_cycle_pull_push_synced_then_next_cycle() {
    let mut fsm = SyncFsm::default();
    let interval = fsm.policy().interval;

    assert_eq!(fsm.handle(Event::Tick(at(0))), vec![Effect::Pull]);
    assert_eq!(fsm.handle(Event::Pulled), vec![Effect::Push]);
    assert_eq!(
        fsm.handle(Event::Applied { at: at(2_000) }),
        vec![Effect::RecordSynced]
    );

    let next = at(2_000).saturating_add(interval);
    assert_eq!(*fsm.state(), State::Synced { next_pull_at: next });
    assert_eq!(fsm.handle(Event::Tick(next)), vec![Effect::Pull]);
}
