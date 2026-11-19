//! Unit test của `sync-fsm`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Test chưa viết có `#[ignore = "TODO: ..."]` và thân `panic!`: bỏ `ignore` mà quên viết thì test ĐỎ (không đạt giả).
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

/// Idle + Tick đến hạn thì Pulling, Effect::Pull
#[test]
#[ignore = "TODO: viết test này"]
fn tick_starts_pull_when_idle() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// có thay đổi thì lập kế hoạch rồi Pushing
#[test]
#[ignore = "TODO: viết test này"]
fn pulled_changes_lead_to_pushing() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// đẩy xong thì Synced
#[test]
#[ignore = "TODO: viết test này"]
fn apply_success_moves_to_synced() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// lỗi thì lùi lịch, thời gian chờ tăng dần
#[test]
#[ignore = "TODO: viết test này"]
fn apply_failure_schedules_retry_with_growing_backoff() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// đến hạn thì thử lại
#[test]
#[ignore = "TODO: viết test này"]
fn retry_when_due_goes_back_to_pushing() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// quá số lần thì cảnh báo, không tự bỏ
#[test]
#[ignore = "TODO: viết test này"]
fn gives_up_to_dead_after_max_attempts() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// đang đẩy thì Tick không sinh việc mới
#[test]
#[ignore = "TODO: viết test này"]
fn tick_while_pushing_does_nothing() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}
