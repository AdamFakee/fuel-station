//! Unit test của `adapter-montech-serial`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Test chưa viết có `#[ignore = "TODO: ..."]` và thân `panic!`: bỏ `ignore` mà quên viết thì test ĐỎ (không đạt giả).
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

/// khung echo giống hệt khung gửi thì bỏ
#[test]
#[ignore = "TODO: viết test này"]
fn strips_echo_of_own_request_before_decoding() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// phản hồi lạc thì bỏ qua
#[test]
#[ignore = "TODO: viết test này"]
fn ignores_replies_with_other_serial_command_or_epoch() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// không có phản hồi hợp lệ thì PortError Timeout
#[test]
#[ignore = "TODO: viết test này"]
fn returns_timeout_error_when_no_valid_reply() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// status khác 0 thì Rejected
#[test]
#[ignore = "TODO: viết test này"]
fn maps_nonzero_ack_status_to_rejected() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// Cần thiết bị thật. Chạy bằng `cargo test -- --ignored`.
#[test]
#[ignore = "hardware"]
fn hardware_read_status_returns_online_pump() {
    panic!("chưa viết test này");
}
