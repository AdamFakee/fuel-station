//! Unit test của `montech-codec`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Test chưa viết có `#[ignore = "TODO: ..."]` và thân `panic!`: bỏ `ignore` mà quên viết thì test ĐỎ (không đạt giả).
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

/// khung 0x01 ON của hãng: 7E 0B 01 D2 04 00 00 08 F9 DA 60 01 96 7F
#[test]
#[ignore = "TODO: viết test này"]
fn encodes_remote_on_frame_matching_vendor_example() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// CRC = XOR từ Length đến byte cuối của Data
#[test]
#[ignore = "TODO: viết test này"]
fn crc_is_xor_from_length_to_last_data_byte() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// serial 1234 -> D2 04 00 00; epoch, lít đều little-endian
#[test]
#[ignore = "TODO: viết test này"]
fn multi_byte_fields_are_little_endian() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// status 0x00 thành công; 0x01, 0x02, 0x03, 0x05 là thất bại theo từng lệnh
#[test]
#[ignore = "TODO: viết test này"]
fn decodes_ack_success_and_failure_status() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// phản hồi 0x06 có 37 byte data, đúng thứ tự trường
#[test]
#[ignore = "TODO: viết test này"]
fn decodes_extended_status_0x06_with_37_data_bytes() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// CRC sai thì trả FrameError
#[test]
#[ignore = "TODO: viết test này"]
fn rejects_frame_with_bad_crc() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// Length lệch, thiếu 0x7E hoặc 0x7F thì trả FrameError
#[test]
#[ignore = "TODO: viết test này"]
fn rejects_frame_with_wrong_length_or_missing_markers() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// giải mã các khung thật đã thu (fixture trong station-testkit)
#[test]
#[ignore = "TODO: viết test này"]
fn decodes_real_captured_frames() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}
