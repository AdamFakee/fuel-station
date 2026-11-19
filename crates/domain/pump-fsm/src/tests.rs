//! Unit test của `pump-fsm`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Test chưa viết có `#[ignore = "TODO: ..."]` và thân `panic!`: bỏ `ignore` mà quên viết thì test ĐỎ (không đạt giả).
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

/// đường chuẩn: mở khóa, bóp cò, bơm xong, khóa lại
#[test]
#[ignore = "TODO: viết test này"]
fn normal_flow_locked_to_pumping_to_locked() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// 0x01 ON, 0x02 ON, 0x03: đúng thứ tự
#[test]
#[ignore = "TODO: viết test này"]
fn unlock_sends_remote_on_then_allow_then_set_limit_in_order() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// 20 s chưa bóp cò thì nhắc một lần
#[test]
#[ignore = "TODO: viết test này"]
fn reminds_once_after_idle_prompt_without_trigger() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// 60 s thì khóa và ghi timed_out
#[test]
#[ignore = "TODO: viết test này"]
fn locks_and_records_timed_out_when_ready_timeout_elapses() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// 0x03 bị từ chối thì hoàn nguyên 0x02 OFF
#[test]
#[ignore = "TODO: viết test này"]
fn reverts_with_allow_off_when_set_limit_rejected() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// khóa sau mọi kết quả
#[test]
#[ignore = "TODO: viết test này"]
fn locks_after_every_result_including_failures() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// bơm ngoài hệ thống: giành lại quyền, khóa, cảnh báo
#[test]
#[ignore = "TODO: viết test này"]
fn takes_back_control_and_alerts_when_pumping_while_locked() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// khóa không được thì FAULTED, chờ Retry
#[test]
#[ignore = "TODO: viết test này"]
fn enters_faulted_when_lock_fails_and_waits_for_retry() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// khởi động: khóa trước
#[test]
#[ignore = "TODO: viết test này"]
fn locks_on_startup_before_accepting_work() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}
