//! Unit test của `access-policy`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Test chưa viết có `#[ignore = "TODO: ..."]` và thân `panic!`: bỏ `ignore` mà quên viết thì test ĐỎ (không đạt giả).
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

/// còn hiệu lực, trong khoảng valid_from..valid_to
#[test]
#[ignore = "TODO: viết test này"]
fn accepts_active_person_inside_validity_window() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// không có trong dữ liệu cục bộ
#[test]
#[ignore = "TODO: viết test này"]
fn rejects_unknown_credential() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// status blocked hoặc inactive
#[test]
#[ignore = "TODO: viết test này"]
fn rejects_blocked_or_inactive_person() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// credential đã thu hồi
#[test]
#[ignore = "TODO: viết test này"]
fn rejects_revoked_credential() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// kiểm biên đúng mili giây
#[test]
#[ignore = "TODO: viết test này"]
fn rejects_expired_and_not_yet_valid_at_exact_boundaries() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// không đọc được dữ liệu thì từ chối, không cho qua
#[test]
#[ignore = "TODO: viết test này"]
fn rejects_on_directory_error_fail_closed() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}
