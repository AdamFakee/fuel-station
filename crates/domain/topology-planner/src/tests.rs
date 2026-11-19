//! Unit test của `topology-planner`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Test chưa viết có `#[ignore = "TODO: ..."]` và thân `panic!`: bỏ `ignore` mà quên viết thì test ĐỎ (không đạt giả).
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

/// cấu hình mẫu 3 trụ hợp lệ
#[test]
#[ignore = "TODO: viết test này"]
fn accepts_three_pumps_each_with_one_sensor_and_one_terminal() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// thiếu cảm biến hoặc máy chấm công
#[test]
#[ignore = "TODO: viết test này"]
fn rejects_pump_without_sensor_or_terminal() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// trùng serial cảm biến
#[test]
#[ignore = "TODO: viết test này"]
fn rejects_duplicate_sensor_serial() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// hai trụ dùng chung một máy chấm công
#[test]
#[ignore = "TODO: viết test này"]
fn rejects_two_pumps_sharing_one_terminal() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// IP, cổng sai định dạng; com_port rỗng
#[test]
#[ignore = "TODO: viết test này"]
fn rejects_invalid_host_port_or_empty_com_port() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// mỗi trụ một cổng COM riêng: hai trụ cùng COM thì từ chối
#[test]
#[ignore = "TODO: viết test này"]
fn rejects_two_pumps_sharing_one_com_port() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// hai máy chấm công cùng địa chỉ thì từ chối
#[test]
#[ignore = "TODO: viết test này"]
fn rejects_two_terminals_with_same_host_and_port() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// trụ bật mà chưa chạy thì StartPump
#[test]
#[ignore = "TODO: viết test này"]
fn starts_enabled_pump_that_is_not_running() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// tắt trụ: chỉ dừng khi đã khóa
#[test]
#[ignore = "TODO: viết test này"]
fn stops_disabled_pump_only_after_it_is_locked() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// đang bơm thì KHÔNG dừng, chờ
#[test]
#[ignore = "TODO: viết test này"]
fn waits_while_pump_is_pumping_instead_of_stopping() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// đổi COM hoặc baud: mở lại, chỉ khi đã khóa
#[test]
#[ignore = "TODO: viết test này"]
fn restarts_sensor_link_when_com_or_baud_changes_and_locked() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// đổi IP hoặc mật khẩu: nối lại máy chấm công đó
#[test]
#[ignore = "TODO: viết test này"]
fn reconnects_terminal_when_host_or_password_changes() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// máy chấm công mới: đẩy toàn bộ danh mục
#[test]
#[ignore = "TODO: viết test này"]
fn pushes_full_catalog_to_new_terminal() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// khớp rồi thì không làm gì
#[test]
#[ignore = "TODO: viết test này"]
fn no_actions_when_running_state_matches() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// Debug của cấu hình không in mật khẩu
#[test]
#[ignore = "TODO: viết test này"]
fn never_includes_terminal_password_in_debug_output() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}
