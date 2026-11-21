//! Test dịch sự kiện của máy chấm công.

use station_core::{Credential, ErrorKind, Method};

use crate::event_mapper::{Mapped, map_event};

fn event(minor: i64, fields: &str) -> String {
    format!(
        r#"{{"ipAddress":"192.168.1.101","dateTime":"2026-11-20T10:15:30+07:00","eventType":"AccessControllerEvent",
        "AccessControllerEvent":{{"majorEventType":5,"subEventType":{minor},"serialNo":4242 {fields}}}}}"#
    )
}

fn identity(mapped: Mapped) -> (Credential, Option<u64>, Option<String>) {
    match mapped {
        Mapped::Identity {
            credential,
            serial,
            time,
        } => (credential, serial, time),
        Mapped::DeviceRejected | Mapped::Ignored => panic!("đáng lẽ là Identity: {mapped:?}"),
    }
}

/// 5/0x4B -> Credential Face, mã số = employeeNo
#[test]
fn maps_face_match_event_to_face_credential() {
    let json = event(0x4B, r#", "employeeNoString":"DRV0007", "name":"Tuấn""#);

    let (credential, serial, time) = identity(map_event(&json).expect("không lỗi"));

    assert_eq!(
        credential,
        Credential {
            method: Method::Face,
            external_id: "DRV0007".to_string()
        }
    );
    assert_eq!(serial, Some(4242));
    assert_eq!(time.as_deref(), Some("2026-11-20T10:15:30+07:00"));
}

/// 5/0x01 -> Credential Card, mã số = cardNo
#[test]
fn maps_card_event_to_card_credential() {
    let json = event(
        0x01,
        r#", "cardNo":"1000079190", "employeeNoString":"VEH0001""#,
    );

    let (credential, _, _) = identity(map_event(&json).expect("không lỗi"));

    assert_eq!(
        credential,
        Credential {
            method: Method::Card,
            external_id: "1000079190".to_string()
        }
    );
}

/// 5/0x26 -> Credential Fingerprint
#[test]
fn maps_fingerprint_match_event() {
    let json = event(0x26, r#", "employeeNoString":"DRV0003""#);

    let (credential, _, _) = identity(map_event(&json).expect("không lỗi"));

    assert_eq!(
        credential,
        Credential {
            method: Method::Fingerprint,
            external_id: "DRV0003".to_string()
        }
    );
}

/// firmware cũ báo employeeNo là số
#[test]
fn employee_number_as_integer_is_accepted() {
    let json = event(0x4B, r#", "employeeNo":12"#);

    let (credential, _, _) = identity(map_event(&json).expect("không lỗi"));

    assert_eq!(credential.external_id, "12");
}

/// 5/21, 5/22 (cửa) và các event không phải xác thực bị bỏ qua
#[test]
fn ignores_door_and_other_non_identity_events() {
    for minor in [21, 22, 0x50, 1024] {
        assert_eq!(
            map_event(&event(minor, "")).expect("không lỗi"),
            Mapped::Ignored,
            "minor {minor}"
        );
    }
    // Khác loại sự kiện hoặc khác major
    let video = r#"{"eventType":"videoloss","dateTime":"2026-11-20T10:00:00+07:00"}"#;
    let other_major = r#"{"AccessControllerEvent":{"majorEventType":3,"subEventType":1}}"#;
    assert_eq!(map_event(video).expect("không lỗi"), Mapped::Ignored);
    assert_eq!(map_event(other_major).expect("không lỗi"), Mapped::Ignored);
}

/// máy tự từ chối (không quyền, vân tay hoặc mặt không khớp) thì nhận biết riêng, không thành credential
#[test]
fn device_rejections_are_recognised_but_not_identities() {
    for minor in [0x09, 0x27, 0x4C, 0x31] {
        assert_eq!(
            map_event(&event(minor, "")).expect("không lỗi"),
            Mapped::DeviceRejected,
            "minor {minor}"
        );
    }
}

/// xác thực thành công mà thiếu mã số thì sai dữ liệu, không đoán
#[test]
fn a_successful_event_without_an_identifier_is_invalid_data() {
    let card = map_event(&event(0x01, "")).expect_err("thiếu cardNo");
    let face =
        map_event(&event(0x4B, r#", "employeeNoString":"  ""#)).expect_err("employeeNo rỗng");

    assert_eq!(card.kind(), ErrorKind::InvalidData);
    assert_eq!(face.kind(), ErrorKind::InvalidData);
}

/// không phải JSON thì `InvalidData`
#[test]
fn malformed_json_is_invalid_data() {
    let error = map_event("<EventNotificationAlert/>").expect_err("XML không phải JSON");

    assert_eq!(error.kind(), ErrorKind::InvalidData);
}

/// giờ máy đổi đúng sang mili giây Unix, có tính múi giờ
#[test]
fn device_time_is_parsed_with_its_time_zone() {
    use crate::event_mapper::parse_device_time;

    assert_eq!(parse_device_time("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(parse_device_time("1970-01-01T07:00:00+07:00"), Some(0));
    assert_eq!(
        parse_device_time("2026-11-18T12:54:07+08:00"),
        Some(1_794_977_647_000)
    );
    assert_eq!(
        parse_device_time("2026-11-18T04:54:07-00:00"),
        Some(1_794_977_647_000)
    );
    assert_eq!(
        parse_device_time("2026-11-18T04:54:07.250Z"),
        Some(1_794_977_647_000)
    );
    assert_eq!(parse_device_time("hôm qua"), None);
    assert_eq!(parse_device_time("2026-13-01T00:00:00Z"), None);
}
