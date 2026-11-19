//! Unit test của `pairing-fsm`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Test chưa viết có `#[ignore = "TODO: ..."]` và thân `panic!`: bỏ `ignore` mà quên viết thì test ĐỎ (không đạt giả).
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

/// tài xế rồi xe trong 60 s thì sinh Authorize
#[test]
#[ignore = "TODO: viết test này"]
fn pairs_when_driver_then_vehicle_within_window() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// xe rồi tài xế cũng ghép được
#[test]
#[ignore = "TODO: viết test này"]
fn pairs_when_vehicle_then_driver_within_window() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// ô được điền theo Person.kind, không theo cách xác thực
#[test]
#[ignore = "TODO: viết test này"]
fn driver_by_face_fingerprint_or_card_all_fill_driver_slot() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// quá 60 s chưa đủ cặp thì Expired và xóa phiên
#[test]
#[ignore = "TODO: viết test này"]
fn expires_when_window_passes_without_pair() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// Rejected không đổi trạng thái, sinh Effect báo từ chối
#[test]
#[ignore = "TODO: viết test này"]
fn rejected_event_keeps_state_and_announces() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// quy tắc khi người cùng loại tới lần hai (xem README, cần bạn quyết)
#[test]
#[ignore = "TODO: viết test này"]
fn second_party_of_same_kind_follows_slot_rule() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// Reset đưa về Idle
#[test]
#[ignore = "TODO: viết test này"]
fn reset_clears_pending_session() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// Paired chỉ sinh Authorize một lần
#[test]
#[ignore = "TODO: viết test này"]
fn paired_emits_authorize_exactly_once() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}
