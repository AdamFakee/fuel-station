//! Unit test của `adapter-cloud-http`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Test chưa viết có `#[ignore = "TODO: ..."]` và thân `panic!`: bỏ `ignore` mà quên viết thì test ĐỎ (không đạt giả).
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

/// JSON -> Change
#[test]
#[ignore = "TODO: viết test này"]
fn parses_changes_response_into_typed_changes() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// JSON cấu hình trạm -> Change (trụ, cảm biến, máy chấm công kèm mật khẩu)
#[test]
#[ignore = "TODO: viết test này"]
fn parses_topology_changes_pump_sensor_terminal() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// chống trùng phía nhận
#[test]
#[ignore = "TODO: viết test này"]
fn publish_sends_idempotency_key_header() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// lỗi tạm thời thì thử lại
#[test]
#[ignore = "TODO: viết test này"]
fn classifies_5xx_and_timeouts_as_retryable() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// lỗi do dữ liệu thì không thử lại
#[test]
#[ignore = "TODO: viết test này"]
fn classifies_4xx_as_rejected_not_retryable() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}
