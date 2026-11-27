//! Test phần đổi dữ liệu của bản HTTP: JSON của server sang `Change`, envelope sang yêu cầu gửi lên server, đổi thời gian.
//! Không gọi mạng: các hàm đổi là hàm thuần.

use station_core::{
    CredentialStatus, ErrorKind, Method, PartyKind, PartyStatus, PortError, TimeMs,
};
use station_ports::cloud_sink::Envelope;
use station_ports::master_data_source::{Change, FaceSource, GoneKind};

use crate::{HttpCloudSink, HttpMasterData, format_rfc3339, parse_rfc3339, stable_id};

fn no_download(_: &str) -> Result<Vec<u8>, PortError> {
    Err(PortError::new(ErrorKind::Internal, "không được tải ảnh"))
}

fn map(item: &str) -> Vec<Change> {
    HttpMasterData::map_item(item, &no_download).unwrap()
}

#[test]
fn maps_pump_with_the_station_pump_number_not_the_cloud_uuid() {
    let changes = map(
        r#"{"seq":1,"entity_type":"pump","entity_id":"u-1","version":3,"deleted":false,
            "data":{"edge_pump_id":4,"name":"Trụ 04","enabled":true}}"#,
    );
    let [Change::Pump(pump)] = changes.as_slice() else {
        panic!("cần đúng một trụ")
    };
    assert_eq!(pump.id.0, 4);
    assert_eq!(pump.name, "Trụ 04");
    assert_eq!(pump.version, 3);
    assert_eq!(pump.cloud_id, "u-1");
}

#[test]
fn maps_sensor_and_terminal_to_the_same_pump_number_and_keeps_the_password() {
    let sensor = map(
        r#"{"entity_type":"pump_sensor","entity_id":"s","version":1,"deleted":false,
            "data":{"edge_pump_id":2,"serial":1234,"com_port":" COM5 ","baud":9600}}"#,
    );
    let [Change::Sensor(sensor)] = sensor.as_slice() else {
        panic!("cần cảm biến")
    };
    assert_eq!(
        (sensor.pump_id.0, sensor.serial.0, sensor.baud),
        (2, 1234, 9600)
    );
    assert_eq!(sensor.com_port, "COM5");

    let terminal = map(
        r#"{"entity_type":"access_terminal","entity_id":"t","version":2,"deleted":false,
            "data":{"edge_pump_id":2,"terminal_code":"T-2","host":"192.168.10.12","port":80,
                    "https":false,"username":"admin","password":"Admin@123"}}"#,
    );
    let [Change::Terminal(terminal)] = terminal.as_slice() else {
        panic!("cần máy chấm công")
    };
    assert_eq!(terminal.pump_id.0, 2);
    assert_eq!(terminal.id.as_str(), "T-2");
    assert_eq!(terminal.password.expose(), "Admin@123");
}

#[test]
fn maps_vehicle_banned_to_blocked_and_ignores_a_legacy_allowed_here_field() {
    let changes = map(
        r#"{"entity_type":"vehicle","entity_id":"v-1","version":5,"deleted":false,
            "data":{"code":"XE1","plate":"29C-124.56","status":"banned","allowed_here":false}}"#,
    );
    let [Change::Party(party)] = changes.as_slice() else {
        panic!("cần một xe")
    };
    assert_eq!(party.person.kind, PartyKind::Vehicle);
    assert_eq!(party.person.status, PartyStatus::Blocked);
    assert_eq!(party.person.name, "29C-124.56");
    assert_eq!(party.person.id.0, stable_id("v-1"));
}

#[test]
fn maps_driver_validity_from_rfc3339() {
    let changes = map(
        r#"{"entity_type":"driver","entity_id":"d-1","version":1,"deleted":false,
            "data":{"code":"TX0101","full_name":"Nguyễn Văn Hùng","status":"active",
                    "valid_from":"2026-01-01T00:00:00Z","valid_to":null}}"#,
    );
    let [Change::Party(party)] = changes.as_slice() else {
        panic!("cần một tài xế")
    };
    assert_eq!(party.person.kind, PartyKind::Driver);
    assert_eq!(party.person.valid_from, Some(TimeMs(1_767_225_600_000)));
    assert_eq!(party.person.valid_to, None);
}

#[test]
fn credential_points_at_the_same_party_id_as_its_owner_and_revoked_is_not_active() {
    let changes = map(
        r#"{"entity_type":"credential","entity_id":"c-1","version":2,"deleted":false,
            "data":{"vehicle_id":"v-1","driver_id":null,"method":"card","external_id":"3862658937","status":"revoked"}}"#,
    );
    let [Change::Credential(credential)] = changes.as_slice() else {
        panic!("cần một thẻ")
    };
    assert_eq!(credential.party_id.0, stable_id("v-1"));
    assert_eq!(credential.method, Method::Card);
    assert_eq!(credential.status, CredentialStatus::Revoked);
    assert_eq!(credential.external_id, "3862658937");
}

#[test]
fn face_credential_downloads_its_image_and_yields_a_face_change() {
    let changes = HttpMasterData::map_item(
        r#"{"entity_type":"credential","entity_id":"c-2","version":1,"deleted":false,
            "data":{"driver_id":"d-1","method":"face","external_id":"TX0101","status":"active","face_file_id":"f-9"}}"#,
        &|file_id| {
            assert_eq!(file_id, "f-9");
            Ok(vec![0xFF, 0xD8, 0xFF])
        },
    )
    .unwrap();
    assert_eq!(changes.len(), 2);
    let Change::Face(face) = &changes[1] else {
        panic!("cần ảnh mặt")
    };
    assert_eq!(face.source, FaceSource::Bytes(vec![0xFF, 0xD8, 0xFF]));
    assert_eq!(face.credential_id.0, stable_id("c-2"));
}

#[test]
fn change_without_data_belongs_to_another_station_and_is_skipped() {
    assert!(
        map(r#"{"entity_type":"pump","entity_id":"x","version":1,"deleted":false}"#).is_empty()
    );
}

/// tài xế, xe, thẻ, trụ bị xóa trên server (không còn dữ liệu, chỉ còn mã): trạm phải biết để gỡ khỏi máy chấm công
#[test]
fn deleted_records_become_gone_changes() {
    for (entity, kind) in [
        ("driver", GoneKind::Party),
        ("vehicle", GoneKind::Party),
        ("credential", GoneKind::Credential),
        ("pump", GoneKind::Pump),
        ("pump_sensor", GoneKind::Sensor),
        ("access_terminal", GoneKind::Terminal),
    ] {
        let changes = map(&format!(
            r#"{{"entity_type":"{entity}","entity_id":"gone-1","version":4,"deleted":true}}"#
        ));
        assert_eq!(
            changes,
            vec![Change::Gone {
                kind,
                cloud_id: "gone-1".to_string(),
                version: 4
            }],
            "{entity}"
        );
    }
}

/// thẻ mặt đã thu hồi (ảnh có thể đã bị xóa trên server): không tải ảnh, chỉ ghi nhận thu hồi
#[test]
fn revoked_face_credential_does_not_download_the_image() {
    let changes = map(
        r#"{"entity_type":"credential","entity_id":"c-9","version":3,"deleted":false,
            "data":{"method":"face","external_id":"TX1","driver_id":"d-1","status":"revoked","face_file_id":"f-1"}}"#,
    );

    assert_eq!(
        changes.len(),
        1,
        "chỉ có thay đổi credential, không có Change::Face"
    );
    assert!(matches!(changes[0], Change::Credential(_)));
}

#[test]
fn stable_id_is_deterministic_positive_and_differs_between_inputs() {
    assert_eq!(stable_id("abc"), stable_id("abc"));
    assert_ne!(stable_id("abc"), stable_id("abd"));
    assert!(stable_id("any-uuid-here") > 0);
}

#[test]
fn rfc3339_round_trips_and_honours_offsets_and_fractions() {
    let time = parse_rfc3339("2026-11-21T07:30:00Z").unwrap();
    assert_eq!(format_rfc3339(time), "2026-11-21T07:30:00Z");
    assert_eq!(parse_rfc3339("2026-11-21T14:30:00+07:00"), Some(time));
    assert_eq!(
        parse_rfc3339("2026-11-21T07:30:00.250Z"),
        Some(TimeMs(time.0 + 250))
    );
    assert_eq!(parse_rfc3339("không phải ngày"), None);
    assert_eq!(parse_rfc3339("1960-01-01T00:00:00Z"), None);
}

fn envelope(topic: &str, payload: &str) -> Envelope {
    Envelope {
        id: "sale:1:42".to_string(),
        topic: topic.to_string(),
        version: 1,
        occurred_at: TimeMs(1_000),
        payload: payload.to_string(),
    }
}

#[test]
fn sale_becomes_a_completed_dispense_session_in_liters_only() {
    let payload = r#"{"session_id":7,"pump_id":1,"pump_name":"Trụ 1","driver_id":2,"vehicle_id":3,
        "driver_code":"TX0101","vehicle_code":"XE1","driver_name":"Hùng","plate":"29C-124.56",
        "sensor_serial":1234,"sale_seq":42,"pumped_ml":55000,"cost_raw":999999,"price_raw":22000,
        "total_ml":900000,"total_cash_raw":123,"started_at_ms":1795249000000,"finished_at_ms":1795249060000}"#;
    let (path, body) = HttpCloudSink::to_request(&envelope("sale.completed", payload)).unwrap();
    assert_eq!(path, "/edge/v1/dispense-sessions");
    assert_eq!(body["edge_ref"], "sale:1:42");
    assert_eq!(body["edge_pump_id"], 1);
    assert_eq!(body["dispensed_ml"], 55_000);
    assert_eq!(body["pump_total_ml"], 900_000);
    assert_eq!(body["status"], "completed");
    assert_eq!(body["vehicle_code"], "XE1");
    assert_eq!(body["driver_code"], "TX0101");
    // Hệ thống chỉ có lít: không được lọt trường tiền ra khỏi trạm.
    for key in ["cost_raw", "price_raw", "total_cash_raw", "cost", "price"] {
        assert!(body.get(key).is_none(), "không được gửi {key}");
    }
}

#[test]
fn closed_sessions_map_to_the_status_the_server_accepts() {
    for (state, edge_state, status) in [
        ("enable_failed", "enable_failed", "failed"),
        ("timed_out", "timed_out", "cancelled"),
        ("cancelled", "cancelled", "cancelled"),
    ] {
        let payload = format!(
            r#"{{"session_id":8,"state":"{state}","closed_at_ms":1795249000000,"pump_id":2}}"#
        );
        let (_, body) = HttpCloudSink::to_request(&envelope("session.closed", &payload)).unwrap();
        assert_eq!(body["edge_state"], edge_state);
        assert_eq!(body["status"], status);
        assert_eq!(body["dispensed_ml"], 0);
    }
}

#[test]
fn unknown_topic_is_rejected_for_good_and_broken_payload_is_invalid_data() {
    let rejected = HttpCloudSink::to_request(&envelope("lạ", "{}")).unwrap_err();
    assert_eq!(rejected.kind(), ErrorKind::Rejected);
    let broken =
        HttpCloudSink::to_request(&envelope("sale.completed", "không phải json")).unwrap_err();
    assert_eq!(broken.kind(), ErrorKind::InvalidData);
    let missing =
        HttpCloudSink::to_request(&envelope("sale.completed", r#"{"session_id":1}"#)).unwrap_err();
    assert_eq!(missing.kind(), ErrorKind::InvalidData);
}

/// số lần yêu cầu đẩy lại đọc từ server; server bản cũ không gửi thì là 0
#[test]
fn maps_the_terminal_resync_number_and_defaults_it_to_zero() {
    let read = |extra: &str| {
        let changes = map(&format!(
            r#"{{"entity_type":"access_terminal","entity_id":"t","version":2,"deleted":false,
                "data":{{"edge_pump_id":2,"terminal_code":"T-2","host":"10.0.0.1"{extra}}}}}"#
        ));
        let [Change::Terminal(terminal)] = changes.as_slice() else {
            panic!("cần máy chấm công")
        };
        terminal.resync_seq
    };

    assert_eq!(read(r#","resync_seq":3"#), 3);
    assert_eq!(read(""), 0);
}
