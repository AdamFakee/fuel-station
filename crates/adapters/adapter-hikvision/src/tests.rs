//! Unit test của `adapter-hikvision`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Test chưa viết có `#[ignore = "TODO: ..."]` và thân `panic!`: bỏ `ignore` mà quên viết thì test ĐỎ (không đạt giả).
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

/// 5/0x4B -> Credential Face, mã số = employeeNo
#[test]
#[ignore = "TODO: viết test này"]
fn maps_face_match_event_to_face_credential() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// 5/0x01 -> Credential Card, mã số = cardNo
#[test]
#[ignore = "TODO: viết test này"]
fn maps_card_event_to_card_credential() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// 5/0x26 -> Credential Fingerprint
#[test]
#[ignore = "TODO: viết test này"]
fn maps_fingerprint_match_event() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// 5/21, 5/22 và các event không phải xác thực bị bỏ qua
#[test]
#[ignore = "TODO: viết test này"]
fn ignores_door_and_other_non_identity_events() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// cùng serial không phát hai lần
#[test]
#[ignore = "TODO: viết test này"]
fn deduplicates_event_seen_via_stream_and_backfill() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// so với vector Digest đã biết
#[test]
#[ignore = "TODO: viết test này"]
fn digest_header_matches_known_vector() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// mẫu PCM -> µ-law đúng giá trị
#[test]
#[ignore = "TODO: viết test này"]
fn g711_encodes_known_samples() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// khung 160 byte, nhịp 20 ms (dùng bộ đếm giờ giả)
#[test]
#[ignore = "TODO: viết test này"]
fn announcer_sends_160_byte_frames_in_realtime_pacing() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// xóa dùng PUT, timeout 60 s
#[test]
#[ignore = "TODO: viết test này"]
fn delete_card_uses_put_with_long_timeout() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// Cần thiết bị thật. Chạy bằng `cargo test -- --ignored`.
#[test]
#[ignore = "hardware"]
fn hardware_alert_stream_receives_event_when_face_scanned() {
    panic!("chưa viết test này");
}

/// Cần thiết bị thật. Chạy bằng `cargo test -- --ignored`.
#[test]
#[ignore = "hardware"]
fn hardware_two_way_audio_plays_beep() {
    panic!("chưa viết test này");
}
