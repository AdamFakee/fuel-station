//! Unit test của `station-testkit`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Test chưa viết có `#[ignore = "TODO: ..."]` và thân `panic!`: bỏ `ignore` mà quên viết thì test ĐỎ (không đạt giả).
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

/// ManualClock không tự chạy
#[test]
#[ignore = "TODO: viết test này"]
fn manual_clock_advances_only_when_told() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// đúng thứ tự đã nạp
#[test]
#[ignore = "TODO: viết test này"]
fn fake_identity_source_replays_in_order() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// ghi lại đủ
#[test]
#[ignore = "TODO: viết test này"]
fn recording_announcer_captures_calls() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}
