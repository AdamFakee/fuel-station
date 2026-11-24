//! Unit test của `adapter-cloud-http`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.
//!
//! Phần đã làm: dữ liệu giả (`mock_data`), nguồn danh mục giả và cloud giả. Phần gọi HTTP thật còn `#[ignore]` vì server chưa có.

use std::collections::HashSet;

use station_core::{CredentialStatus, ErrorKind, Method, PartyKind, PartyStatus, TimeMs};
use station_ports::cloud_sink::{CloudSink, Envelope};
use station_ports::master_data_source::{Change, Cursor, MasterDataSource};

use super::*;

fn config() -> MockConfig {
    MockConfig::default()
}

fn all_changes() -> Vec<Change> {
    initial_changes(&config())
}

fn parties(changes: &[Change]) -> Vec<&station_ports::master_data_source::PartyRecord> {
    changes
        .iter()
        .filter_map(|c| match c {
            Change::Party(p) => Some(p),
            Change::Credential(_)
            | Change::Face(_)
            | Change::Pump(_)
            | Change::Sensor(_)
            | Change::Terminal(_)
            | Change::Removed(_)
            | Change::Gone { .. } => None,
        })
        .collect()
}

fn credentials(changes: &[Change]) -> Vec<&station_ports::master_data_source::CredentialRecord> {
    changes
        .iter()
        .filter_map(|c| match c {
            Change::Credential(r) => Some(r),
            Change::Party(_)
            | Change::Face(_)
            | Change::Pump(_)
            | Change::Sensor(_)
            | Change::Terminal(_)
            | Change::Removed(_)
            | Change::Gone { .. } => None,
        })
        .collect()
}

// ---- dữ liệu giả ---------------------------------------------------------------------------------

/// 300 tài xế, 150 xe, 3 trụ (mỗi trụ một cảm biến và một máy chấm công)
#[test]
fn default_mock_has_300_drivers_150_vehicles_and_3_pumps() {
    let changes = all_changes();

    let people = parties(&changes);
    let drivers = people
        .iter()
        .filter(|p| p.person.kind == PartyKind::Driver)
        .count();
    let vehicles = people
        .iter()
        .filter(|p| p.person.kind == PartyKind::Vehicle)
        .count();
    let pumps = changes
        .iter()
        .filter(|c| matches!(c, Change::Pump(_)))
        .count();
    let sensors = changes
        .iter()
        .filter(|c| matches!(c, Change::Sensor(_)))
        .count();
    let terminals = changes
        .iter()
        .filter(|c| matches!(c, Change::Terminal(_)))
        .count();

    assert_eq!((drivers, vehicles), (300, 150));
    assert_eq!((pumps, sensors, terminals), (3, 3, 3));
}

/// cùng cấu hình thì cùng dữ liệu
#[test]
fn mock_data_is_deterministic() {
    assert_eq!(initial_changes(&config()), initial_changes(&config()));
}

/// đổi hạt giống thì tên đổi (dữ liệu không cố định cứng), nhưng mã không đổi
#[test]
fn a_different_seed_changes_names_but_not_codes() {
    let other = MockConfig {
        seed: 7,
        ..config()
    };

    let a = initial_changes(&config());
    let b = initial_changes(&other);

    let names = |changes: &[Change]| {
        parties(changes)
            .iter()
            .map(|p| p.person.name.clone())
            .collect::<Vec<_>>()
    };
    let codes = |changes: &[Change]| {
        parties(changes)
            .iter()
            .map(|p| p.person.code.clone())
            .collect::<Vec<_>>()
    };
    assert_ne!(names(&a), names(&b));
    assert_eq!(codes(&a), codes(&b));
}

/// xe chỉ có thẻ NFC; tài xế có thẻ, và một phần có mặt, vân tay
#[test]
fn vehicles_only_have_cards_while_drivers_have_cards_faces_and_fingerprints() {
    let changes = all_changes();
    let creds = credentials(&changes);

    let methods_of = |kind: PartyKind| -> HashSet<Method> {
        let ids: HashSet<_> = parties(&changes)
            .iter()
            .filter(|p| p.person.kind == kind)
            .map(|p| p.person.id)
            .collect();
        creds
            .iter()
            .filter(|c| ids.contains(&c.party_id))
            .map(|c| c.method)
            .collect()
    };

    assert_eq!(
        methods_of(PartyKind::Vehicle),
        HashSet::from([Method::Card])
    );
    assert_eq!(
        methods_of(PartyKind::Driver),
        HashSet::from([Method::Card, Method::Face, Method::Fingerprint])
    );
}

/// mã người, mã nhân viên, mã credential, số thẻ đang hiệu lực, serial, COM, địa chỉ máy chấm công đều duy nhất
#[test]
fn identifiers_are_unique() {
    let changes = all_changes();
    let people = parties(&changes);
    let creds = credentials(&changes);

    let ids: HashSet<_> = people.iter().map(|p| p.person.id).collect();
    let codes: HashSet<_> = people.iter().map(|p| p.person.code.clone()).collect();
    let cred_ids: HashSet<_> = creds.iter().map(|c| c.id).collect();
    let active_cards: Vec<_> = creds
        .iter()
        .filter(|c| c.method == Method::Card && c.status == CredentialStatus::Active)
        .map(|c| c.external_id.clone())
        .collect();
    let active_card_set: HashSet<_> = active_cards.iter().cloned().collect();
    let coms: HashSet<_> = changes
        .iter()
        .filter_map(|c| match c {
            Change::Sensor(s) => Some(s.com_port.clone()),
            _ => None,
        })
        .collect();
    let hosts: HashSet<_> = changes
        .iter()
        .filter_map(|c| match c {
            Change::Terminal(t) => Some((t.host.clone(), t.port)),
            _ => None,
        })
        .collect();

    assert_eq!(ids.len(), 450);
    assert_eq!(codes.len(), 450);
    assert_eq!(cred_ids.len(), creds.len());
    assert_eq!(
        active_card_set.len(),
        active_cards.len(),
        "số thẻ đang hiệu lực không trùng"
    );
    assert_eq!((coms.len(), hosts.len()), (3, 3));
}

/// mọi mã nhân viên hợp lệ với ràng buộc của DB (chữ và số, tối đa 32), và `version` đều từ 1
#[test]
fn codes_fit_the_database_rules_and_versions_start_at_one() {
    let changes = all_changes();

    for party in parties(&changes) {
        let code = &party.person.code;
        assert!(
            code.len() <= 32 && code.chars().all(|c| c.is_ascii_alphanumeric()),
            "mã {code}"
        );
        assert!(party.version >= 1);
    }
    for credential in credentials(&changes) {
        assert!(credential.version >= 1);
    }
}

/// người luôn đứng trước credential của họ (adapter-sqlite đòi thứ tự này)
#[test]
fn every_party_comes_before_its_credentials() {
    let changes = all_changes();
    let mut seen = HashSet::new();

    for change in &changes {
        match change {
            Change::Party(p) => {
                seen.insert(p.person.id);
            }
            Change::Credential(c) => assert!(
                seen.contains(&c.party_id),
                "credential {:?} đứng trước người",
                c.id
            ),
            Change::Face(_)
            | Change::Pump(_)
            | Change::Sensor(_)
            | Change::Terminal(_)
            | Change::Removed(_)
            | Change::Gone { .. } => {}
        }
    }
}

/// có đủ các tình huống thật: bị cấm, ngừng hoạt động, hết hạn, chưa tới hạn, thẻ đã thu hồi
#[test]
fn data_contains_blocked_inactive_expired_not_yet_valid_and_revoked_cases() {
    let changes = all_changes();
    let people = parties(&changes);
    let now = config().now;

    let count =
        |f: &dyn Fn(&station_core::Person) -> bool| people.iter().filter(|p| f(&p.person)).count();
    assert!(count(&|p| p.status == PartyStatus::Blocked) > 0);
    assert!(count(&|p| p.status == PartyStatus::Inactive) > 0);
    assert!(
        count(&|p| p.valid_to.is_some_and(|to| to < now)) > 0,
        "có người đã hết hạn"
    );
    assert!(
        count(&|p| p.valid_from.is_some_and(|from| from > now)) > 0,
        "có người chưa tới hạn"
    );
    assert!(
        credentials(&changes)
            .iter()
            .any(|c| c.status == CredentialStatus::Revoked)
    );
}

/// cấu hình trạm giả hợp lệ theo `topology-planner` (ở đây kiểm các điều kiện cơ bản: mỗi trụ đủ cảm biến và máy chấm công)
#[test]
fn every_pump_has_exactly_one_sensor_and_one_terminal() {
    let changes = all_changes();

    for pump in 1..=3 {
        let sensors = changes
            .iter()
            .filter(|c| matches!(c, Change::Sensor(s) if s.pump_id.0 == pump))
            .count();
        let terminals = changes
            .iter()
            .filter(|c| matches!(c, Change::Terminal(t) if t.pump_id.0 == pump))
            .count();
        assert_eq!((sensors, terminals), (1, 1), "trụ {pump}");
    }
}

// ---- nguồn danh mục giả ---------------------------------------------------------------------------

/// kéo từng lô theo cursor đến hết: đủ mọi thay đổi, mỗi lô không quá `page_size`, lô cuối `has_more = false`
#[test]
fn pulling_all_pages_returns_every_change_in_order() {
    let source = MockMasterData::new(&config());
    let expected = all_changes();

    let mut cursor: Option<Cursor> = None;
    let mut pulled = Vec::new();
    let mut pages = 0;
    loop {
        let batch = source.pull(cursor.as_ref()).expect("không lỗi");
        assert!(batch.changes.len() <= 200);
        pulled.extend(batch.changes);
        pages += 1;
        cursor = Some(batch.next_cursor);
        if !batch.has_more {
            break;
        }
    }

    assert_eq!(pulled, expected);
    assert_eq!(pages, expected.len().div_ceil(200));
    assert!(pages > 1, "dữ liệu đủ lớn để phải chia nhiều lô");
}

/// kéo tiếp từ cursor cuối thì rỗng và `has_more = false`; cursor vượt cuối không lỗi
#[test]
fn pulling_from_the_end_returns_nothing() {
    let source = MockMasterData::new(&config());
    let end = Cursor(source.len().to_string());
    let beyond = Cursor((source.len() + 50).to_string());

    for cursor in [&end, &beyond] {
        let batch = source.pull(Some(cursor)).expect("không lỗi");
        assert!(batch.changes.is_empty() && !batch.has_more);
    }
}

/// cursor sai định dạng là `InvalidData`
#[test]
fn a_malformed_cursor_is_invalid_data() {
    let source = MockMasterData::new(&config());

    let error = source
        .pull(Some(&Cursor("khong-phai-so".to_string())))
        .expect_err("cursor sai");

    assert_eq!(error.kind(), ErrorKind::InvalidData);
}

/// kéo lại cùng cursor cho cùng kết quả
#[test]
fn pulling_the_same_cursor_twice_gives_the_same_batch() {
    let source = MockMasterData::new(&config());
    let cursor = Cursor("100".to_string());

    assert_eq!(
        source.pull(Some(&cursor)).expect("không lỗi"),
        source.pull(Some(&cursor)).expect("không lỗi")
    );
}

/// đợt cập nhật nối thêm sau khi đã kéo hết: cursor cũ kéo tiếp chỉ nhận phần mới
#[test]
fn published_updates_are_picked_up_by_continuing_from_the_old_cursor() {
    let source = MockMasterData::new(&config());
    let mut cursor: Option<Cursor> = None;
    loop {
        let batch = source.pull(cursor.as_ref()).expect("không lỗi");
        cursor = Some(batch.next_cursor);
        if !batch.has_more {
            break;
        }
    }
    let wave = update_wave(&config());
    source.publish(wave.clone());

    let batch = source.pull(cursor.as_ref()).expect("không lỗi");

    assert_eq!(batch.changes, wave);
    assert!(!batch.has_more);
}

/// đợt cập nhật: cấm tài xế (version 2), thu hồi thẻ (version 2) rồi cấp thẻ mới, thêm tài xế mới
#[test]
fn update_wave_blocks_revokes_and_adds() {
    let wave = update_wave(&config());

    let blocked = parties(&wave)
        .into_iter()
        .find(|p| p.version == 2)
        .expect("có bản cấm");
    assert_eq!(blocked.person.status, PartyStatus::Blocked);
    assert_eq!(blocked.person.id, driver_party_id(2));
    let creds = credentials(&wave);
    assert!(
        creds
            .iter()
            .any(|c| c.status == CredentialStatus::Revoked && c.version == 2)
    );
    assert!(
        creds
            .iter()
            .any(|c| c.status == CredentialStatus::Active && c.version == 1)
    );
    let new_driver = parties(&wave)
        .into_iter()
        .find(|p| p.person.id == driver_party_id(300))
        .expect("tài xế mới");
    assert_eq!(new_driver.person.code, "DRV0301");
}

/// cấu hình nhỏ hơn cũng dùng được (cho test nhanh)
#[test]
fn a_smaller_config_scales_down() {
    let small = MockConfig {
        drivers: 10,
        vehicles: 4,
        pumps: 1,
        page_size: 5,
        ..config()
    };

    let source = MockMasterData::new(&small);

    let changes = initial_changes(&small);
    assert_eq!(parties(&changes).len(), 14);
    assert_eq!(source.pull(None).expect("không lỗi").changes.len(), 5);
}

// ---- cloud giả --------------------------------------------------------------------------------------

fn envelope(id: &str) -> Envelope {
    Envelope {
        id: id.to_string(),
        topic: "sale.completed".to_string(),
        version: 1,
        occurred_at: TimeMs(1_000),
        payload: "{}".to_string(),
    }
}

/// gửi lại cùng `id` thì không lưu thêm
#[test]
fn mock_sink_deduplicates_by_envelope_id() {
    let sink = MockCloudSink::new();

    sink.publish(&envelope("sale:1234:1")).expect("không lỗi");
    sink.publish(&envelope("sale:1234:1")).expect("không lỗi");
    sink.publish(&envelope("sale:1234:2")).expect("không lỗi");

    let ids: Vec<String> = sink.received().into_iter().map(|e| e.id).collect();
    assert_eq!(ids, vec!["sale:1234:1", "sale:1234:2"]);
}

/// lỗi giả lập: tạm thời thì thử lại được, từ chối thì không; hết lỗi thì trở lại bình thường
#[test]
fn mock_sink_can_simulate_transient_and_permanent_failures() {
    let sink = MockCloudSink::new();
    sink.fail_next(2, ErrorKind::Unavailable);
    sink.fail_next(1, ErrorKind::Rejected);

    let first = sink.publish(&envelope("a")).expect_err("lỗi 1");
    let second = sink.publish(&envelope("a")).expect_err("lỗi 2");
    let third = sink.publish(&envelope("a")).expect_err("lỗi 3");
    sink.publish(&envelope("a")).expect("hết lỗi");

    assert!(first.is_retryable() && second.is_retryable());
    assert!(!third.is_retryable());
    assert_eq!(sink.received().len(), 1);
}

// ---- phần gọi HTTP thật (chờ server) --------------------------------------------------------------

/// JSON -> Change
#[test]
#[ignore = "chờ server thật"]
fn parses_changes_response_into_typed_changes() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// JSON cấu hình trạm -> Change (trụ, cảm biến, máy chấm công kèm mật khẩu)
#[test]
#[ignore = "chờ server thật"]
fn parses_topology_changes_pump_sensor_terminal() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// chống trùng phía nhận
#[test]
#[ignore = "chờ server thật"]
fn publish_sends_idempotency_key_header() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// lỗi tạm thời thì thử lại
#[test]
#[ignore = "chờ server thật"]
fn classifies_5xx_and_timeouts_as_retryable() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

/// lỗi do dữ liệu thì không thử lại
#[test]
#[ignore = "chờ server thật"]
fn classifies_4xx_as_rejected_not_retryable() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}

mod catalog;
mod http_mapping;
