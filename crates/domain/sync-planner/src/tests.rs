//! Unit test của `sync-planner`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Test chưa viết có `#[ignore = "TODO: ..."]` và thân `panic!`: bỏ `ignore` mà quên viết thì test ĐỎ (không đạt giả).
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

/// thứ tự thêm
#[test]
#[ignore = "TODO: viết test này"]
fn adds_person_before_card_before_face() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// thứ tự xóa ngược lại
#[test]
#[ignore = "TODO: viết test này"]
fn deletes_card_and_face_before_person() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// đã đẩy đủ version thì bỏ qua
#[test]
#[ignore = "TODO: viết test này"]
fn skips_items_already_pushed_at_desired_version() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// thu hồi thẻ chỉ sinh lệnh xóa thẻ, không xóa người
#[test]
#[ignore = "TODO: viết test này"]
fn revoked_card_yields_only_delete_card() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// cùng đầu vào cho cùng kế hoạch (idempotent)
#[test]
#[ignore = "TODO: viết test này"]
fn same_input_gives_same_plan() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// tài xế và xe không gắn trụ: mỗi bản ghi được đẩy xuống đủ mọi máy chấm công
#[test]
#[ignore = "TODO: viết test này"]
fn every_party_is_planned_for_every_terminal() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// máy chấm công mới thì đẩy TOÀN BỘ danh mục, không chỉ thay đổi mới
#[test]
#[ignore = "TODO: viết test này"]
fn new_terminal_gets_full_catalog() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}
