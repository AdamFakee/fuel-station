//! Unit test của `adapter-sqlite`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Test chưa viết có `#[ignore = "TODO: ..."]` và thân `panic!`: bỏ `ignore` mà quên viết thì test ĐỎ (không đạt giả).
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

/// chạy 0001_init.sql trên DB trống
#[test]
#[ignore = "TODO: viết test này"]
fn migration_applies_cleanly_on_empty_database() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// ràng buộc xe chỉ có thẻ
#[test]
#[ignore = "TODO: viết test này"]
fn vehicle_cannot_have_face_or_fingerprint_credential() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// trùng mã đang hiệu lực bị chặn, thu hồi rồi dùng lại được
#[test]
#[ignore = "TODO: viết test này"]
fn active_credential_code_is_unique_but_reusable_after_revoke() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// trigger chặn bước nhảy sai
#[test]
#[ignore = "TODO: viết test này"]
fn session_state_rejects_invalid_transition() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// lỗi giữa chừng thì cả hai cùng hoàn tác
#[test]
#[ignore = "TODO: viết test này"]
fn sale_and_outbox_are_written_atomically() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// không sửa được dòng đã ghi
#[test]
#[ignore = "TODO: viết test này"]
fn auth_log_is_append_only() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// dòng đã gửi không đổi lại
#[test]
#[ignore = "TODO: viết test này"]
fn outbox_sent_rows_are_final_and_content_immutable() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// lỗi thì không dời cursor
#[test]
#[ignore = "TODO: viết test này"]
fn apply_changes_rolls_back_cursor_on_failure() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// version cũ không ghi đè bản mới
#[test]
#[ignore = "TODO: viết test này"]
fn stale_version_does_not_overwrite_newer() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// một trụ một cảm biến, một máy chấm công
#[test]
#[ignore = "TODO: viết test này"]
fn pump_has_at_most_one_sensor_and_one_terminal() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// view station_config không có mật khẩu
#[test]
#[ignore = "TODO: viết test này"]
fn station_config_view_hides_terminal_password() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// phát hiện trụ thiếu cảm biến hoặc máy chấm công
#[test]
#[ignore = "TODO: viết test này"]
fn station_config_issues_reports_pump_missing_sensor_or_terminal() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// COM trùng, địa chỉ máy chấm công trùng bị DB chặn
#[test]
#[ignore = "TODO: viết test này"]
fn com_port_and_terminal_address_are_unique() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// áp cấu hình trạm và dời cursor trong một giao dịch
#[test]
#[ignore = "TODO: viết test này"]
fn applying_topology_change_is_atomic_with_cursor() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// phiên ghi lại trụ nào (mã và tên lúc đó)
#[test]
#[ignore = "TODO: viết test này"]
fn session_records_which_pump_and_keeps_name_snapshot() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// chạy bộ test hợp đồng của station-testkit
#[test]
#[ignore = "TODO: viết test này"]
fn passes_directory_contract_suite() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}
