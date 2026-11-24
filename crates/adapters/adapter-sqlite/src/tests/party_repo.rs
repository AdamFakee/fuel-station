//! Test của `PartyRepo` trên SQLite: áp thay đổi, cursor, cấu hình trạm và các dòng đồng bộ xuống máy chấm công.

use station_core::{
    CredentialId, CredentialStatus, ErrorKind, Method, PartyId, PartyKind, PartyStatus, Person,
    PumpId, Secret, SensorSerial, TerminalId, TimeMs,
};
use station_ports::master_data_source::{
    Change, CredentialRecord, Cursor, FaceRecord, FaceSource, GoneKind, PartyRecord, PullBatch,
    PumpRecord, Removed, SensorRecord, TerminalRecord,
};
use station_ports::party_repo::{PartyRepo, SyncAction, SyncFailure, SyncKey, SyncRecord, SyncRow};
use station_ports::terminal_admin::TerminalCommand;

use super::{SqliteStore, count_rows};

const NOW: TimeMs = TimeMs(1_000_000);

// ---- dựng dữ liệu -------------------------------------------------------------------------------

fn person(id: i64, kind: PartyKind, status: PartyStatus) -> Person {
    Person {
        id: PartyId(id),
        kind,
        code: format!("p{id}"),
        name: format!("Người {id}"),
        status,
        valid_from: None,
        valid_to: None,
        allowed_here: true,
    }
}

fn party(id: i64, version: u64) -> Change {
    party_with(person(id, PartyKind::Driver, PartyStatus::Active), version)
}

fn party_with(person: Person, version: u64) -> Change {
    Change::Party(PartyRecord {
        cloud_id: format!("cp{}", person.id.0),
        person,
        plate: None,
        version,
    })
}

fn credential(
    id: i64,
    party: i64,
    method: Method,
    code: &str,
    status: CredentialStatus,
    version: u64,
) -> Change {
    Change::Credential(CredentialRecord {
        id: CredentialId(id),
        party_id: PartyId(party),
        method,
        external_id: code.to_string(),
        status,
        cloud_id: format!("cc{id}"),
        version,
    })
}

fn card(id: i64, party: i64, code: &str, version: u64) -> Change {
    credential(
        id,
        party,
        Method::Card,
        code,
        CredentialStatus::Active,
        version,
    )
}

fn pump(id: i64, version: u64) -> Change {
    Change::Pump(PumpRecord {
        id: PumpId(id),
        name: format!("Trụ {id}"),
        note: None,
        enabled: true,
        cloud_id: format!("pump{id}"),
        version,
    })
}

fn sensor(serial: u32, pump_id: i64, com: &str, version: u64) -> Change {
    Change::Sensor(SensorRecord {
        serial: SensorSerial(serial),
        pump_id: PumpId(pump_id),
        com_port: com.to_string(),
        baud: 9600,
        cloud_id: format!("sensor-of-pump{pump_id}"),
        version,
    })
}

fn terminal(id: &str, pump_id: i64, host: &str, version: u64) -> Change {
    Change::Terminal(TerminalRecord {
        id: TerminalId::new(id),
        pump_id: PumpId(pump_id),
        host: host.to_string(),
        port: 80,
        https: false,
        username: "admin".to_string(),
        password: Secret::new("mat-khau-that"),
        cloud_id: format!("term{id}"),
        version,
    })
}

fn batch(changes: Vec<Change>, cursor: &str) -> PullBatch {
    PullBatch {
        changes,
        next_cursor: Cursor(cursor.to_string()),
        has_more: false,
    }
}

fn apply(store: &SqliteStore, changes: Vec<Change>, cursor: &str) {
    store
        .apply(&batch(changes, cursor), NOW)
        .expect("áp lô thay đổi");
}

/// Cửa hàng đã có trụ 1 với máy chấm công T1 (và T2 ở trụ 2 nếu `two`).
fn store_with_terminals(two: bool) -> SqliteStore {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    let mut changes = vec![pump(1, 1), terminal("T1", 1, "192.168.1.1", 1)];
    if two {
        changes.push(pump(2, 1));
        changes.push(terminal("T2", 2, "192.168.1.2", 1));
    }
    apply(&store, changes, "c0");
    store
}

fn pending(store: &SqliteStore) -> Vec<SyncRow> {
    store
        .pending_sync(TimeMs(u64::MAX / 4), 1_000)
        .expect("đọc dòng đồng bộ")
}

fn key(terminal: &str, record: SyncRecord) -> SyncKey {
    SyncKey {
        terminal: TerminalId::new(terminal),
        record,
    }
}

fn person_key(terminal: &str, id: i64) -> SyncKey {
    key(terminal, SyncRecord::Person(PartyId(id)))
}

fn sync_state(store: &SqliteStore, k: &SyncKey) -> String {
    let (kind, id) = match k.record {
        SyncRecord::Person(p) => ("party", p.0),
        SyncRecord::Card(c) | SyncRecord::Face(c) => ("credential", c.0),
    };
    store
        .with_connection(|c| {
            c.query_row(
                "SELECT state FROM terminal_sync WHERE terminal_id = ?1 AND kind = ?2 AND ref_id = ?3",
                rusqlite::params![k.terminal.as_str(), kind, id],
                |r| r.get(0),
            )
        })
        .expect("đọc trạng thái đồng bộ")
}

// ---- áp thay đổi và cursor ----------------------------------------------------------------------

/// áp lô: ghi danh mục, dời cursor, và đặt dòng đồng bộ của MỌI máy về `pending`
#[test]
fn apply_stores_party_moves_cursor_and_marks_every_terminal_pending() {
    let store = store_with_terminals(true);
    assert_eq!(
        store.cursor().expect("không lỗi"),
        Some(Cursor("c0".to_string()))
    );

    let report = store
        .apply(&batch(vec![party(7, 1)], "c1"), NOW)
        .expect("không lỗi");

    assert_eq!((report.applied, report.skipped_stale), (1, 0));
    assert_eq!(
        store.cursor().expect("không lỗi"),
        Some(Cursor("c1".to_string()))
    );
    let rows = pending(&store);
    let terminals: Vec<&str> = rows.iter().map(|r| r.key.terminal.as_str()).collect();
    assert_eq!(terminals, vec!["T1", "T2"]);
    assert!(
        rows.iter()
            .all(|r| r.action == SyncAction::Upsert && r.pushed_version.is_none())
    );
}

/// version cũ không ghi đè bản mới, và không làm đồng bộ lại vô ích
#[test]
fn stale_version_does_not_overwrite_newer() {
    let store = store_with_terminals(false);
    let newer = party_with(person(7, PartyKind::Driver, PartyStatus::Active), 5);
    apply(&store, vec![newer], "c1");
    store
        .mark_synced(&person_key("T1", 7), 5, NOW)
        .expect("không lỗi");
    let mut older_person = person(7, PartyKind::Driver, PartyStatus::Blocked);
    older_person.name = "Tên cũ".to_string();

    let report = store
        .apply(
            &batch(vec![party_with(older_person, 4), party(7, 5)], "c2"),
            NOW,
        )
        .expect("không lỗi");

    assert_eq!((report.applied, report.skipped_stale), (0, 2));
    let name: String = store
        .with_connection(|c| c.query_row("SELECT name FROM party WHERE id = 7", [], |r| r.get(0)))
        .expect("đọc tên");
    assert_eq!(name, "Người 7");
    assert_eq!(
        sync_state(&store, &person_key("T1", 7)),
        "synced",
        "không đồng bộ lại vô ích"
    );
}

/// version 0 không hợp lệ (0 là "chưa từng đẩy")
#[test]
fn version_zero_is_invalid_data() {
    let store = store_with_terminals(false);

    let error = store
        .apply(&batch(vec![party(7, 0)], "c1"), NOW)
        .expect_err("version 0");

    assert_eq!(error.kind(), ErrorKind::InvalidData);
    assert_eq!(count_rows(&store, "party"), 0);
}

/// credential nhắc tới người không còn trong danh mục (đã xóa trên server): bỏ riêng credential đó, lô vẫn áp và cursor dời
#[test]
fn credential_of_a_missing_person_is_skipped_without_blocking_the_batch() {
    let store = store_with_terminals(false);

    let report = store
        .apply(&batch(vec![party(1, 1), card(10, 99, "X", 1)], "c1"), NOW)
        .expect("lô vẫn áp được");

    assert_eq!(report.applied, 1);
    assert_eq!(count_rows(&store, "party"), 1);
    assert_eq!(count_rows(&store, "credential"), 0);
    assert_eq!(
        store.cursor().expect("không lỗi"),
        Some(Cursor("c1".to_string()))
    );
}

/// áp cấu hình trạm và dời cursor trong một giao dịch: thay đổi vi phạm ràng buộc bị bỏ riêng, phần còn lại của lô vẫn được áp
#[test]
fn applying_topology_change_skips_only_the_conflicting_record() {
    let store = store_with_terminals(false);
    apply(&store, vec![sensor(1001, 1, "COM1", 1)], "c1");

    // Trụ 2 hợp lệ nhưng cảm biến của nó trùng COM1 với trụ 1: chỉ cảm biến bị bỏ, trụ 2 vẫn được ghi.
    let report = store
        .apply(
            &batch(vec![pump(2, 1), sensor(1002, 2, "COM1", 1)], "c2"),
            NOW,
        )
        .expect("lô vẫn áp được");

    assert_eq!(report.applied, 1);
    assert_eq!(count_rows(&store, "pump"), 2, "trụ 2 được ghi");
    assert_eq!(count_rows(&store, "sensor"), 1, "cảm biến trùng COM bị bỏ");
    assert_eq!(
        store.cursor().expect("không lỗi"),
        Some(Cursor("c2".to_string()))
    );
}

// ---- hành động và máy chấm công mới -------------------------------------------------------------

/// thu hồi credential và cấm người sinh hành động xóa
#[test]
fn revoked_credential_and_blocked_person_become_delete_actions() {
    let store = store_with_terminals(false);
    apply(
        &store,
        vec![
            party(1, 1),
            party_with(person(2, PartyKind::Driver, PartyStatus::Blocked), 1),
            card(10, 1, "C1", 1),
            credential(11, 1, Method::Card, "C2", CredentialStatus::Revoked, 1),
        ],
        "c1",
    );

    let rows = pending(&store);

    let by_record = |record: SyncRecord| {
        rows.iter()
            .find(|r| r.key.record == record)
            .map(|r| r.action)
    };
    assert_eq!(
        by_record(SyncRecord::Person(PartyId(1))),
        Some(SyncAction::Upsert)
    );
    assert_eq!(
        by_record(SyncRecord::Person(PartyId(2))),
        Some(SyncAction::Delete)
    );
    assert_eq!(
        by_record(SyncRecord::Card(CredentialId(10))),
        Some(SyncAction::Upsert)
    );
    assert_eq!(
        by_record(SyncRecord::Card(CredentialId(11))),
        Some(SyncAction::Delete)
    );
}

/// thẻ và mặt của người bị cấm cũng là hành động xóa (máy đòi có người trước rồi mới nhận thẻ, nên không đẩy thẻ của người không được đẩy)
#[test]
fn credentials_of_a_blocked_person_become_delete_actions() {
    let store = store_with_terminals(false);
    apply(
        &store,
        vec![
            party_with(person(5, PartyKind::Driver, PartyStatus::Blocked), 1),
            card(50, 5, "BLOCKEDCARD", 1),
            credential(51, 5, Method::Face, "p5", CredentialStatus::Active, 1),
        ],
        "c1",
    );

    let rows = pending(&store);

    let action_of = |record: SyncRecord| {
        rows.iter()
            .find(|r| r.key.record == record)
            .map(|r| r.action)
    };
    assert_eq!(
        action_of(SyncRecord::Card(CredentialId(50))),
        Some(SyncAction::Delete)
    );
    assert_eq!(
        action_of(SyncRecord::Face(CredentialId(51))),
        Some(SyncAction::Delete)
    );
}

/// người được bỏ cấm thì thẻ của họ lại được đẩy
#[test]
fn credentials_are_pushed_again_when_the_person_is_unblocked() {
    let store = store_with_terminals(false);
    apply(
        &store,
        vec![
            party_with(person(5, PartyKind::Driver, PartyStatus::Blocked), 1),
            card(50, 5, "C", 1),
        ],
        "c1",
    );
    apply(
        &store,
        vec![party_with(
            person(5, PartyKind::Driver, PartyStatus::Active),
            2,
        )],
        "c2",
    );

    let rows = pending(&store);

    let card_row = rows
        .iter()
        .find(|r| r.key.record == SyncRecord::Card(CredentialId(50)))
        .expect("có dòng thẻ");
    assert_eq!(card_row.action, SyncAction::Upsert);
}
/// vân tay chưa đồng bộ được: không sinh dòng đồng bộ
#[test]
fn fingerprint_credentials_are_not_queued_for_sync() {
    let store = store_with_terminals(false);

    apply(
        &store,
        vec![
            party(1, 1),
            credential(
                10,
                1,
                Method::Fingerprint,
                "p1",
                CredentialStatus::Active,
                1,
            ),
        ],
        "c1",
    );

    let credential_rows = pending(&store)
        .into_iter()
        .filter(|r| matches!(r.key.record, SyncRecord::Card(_) | SyncRecord::Face(_)))
        .count();
    assert_eq!(credential_rows, 0);
}

/// máy chấm công mới nhận TOÀN BỘ danh mục hiện có
#[test]
fn a_new_terminal_gets_the_full_existing_catalog() {
    let store = store_with_terminals(false);
    apply(
        &store,
        vec![party(1, 3), party(2, 1), card(10, 1, "C1", 2)],
        "c1",
    );
    for record in [
        SyncRecord::Person(PartyId(1)),
        SyncRecord::Person(PartyId(2)),
        SyncRecord::Card(CredentialId(10)),
    ] {
        let version = if record == SyncRecord::Person(PartyId(2)) {
            1
        } else if record == SyncRecord::Person(PartyId(1)) {
            3
        } else {
            2
        };
        store
            .mark_synced(&key("T1", record), version, NOW)
            .expect("không lỗi");
    }
    assert!(pending(&store).is_empty());

    apply(
        &store,
        vec![pump(2, 1), terminal("T2", 2, "192.168.1.2", 1)],
        "c2",
    );

    let rows = pending(&store);
    assert!(
        rows.iter().all(|r| r.key.terminal.as_str() == "T2"),
        "máy cũ không có việc"
    );
    assert_eq!(rows.len(), 3);
    let party1 = rows
        .iter()
        .find(|r| r.key.record == SyncRecord::Person(PartyId(1)))
        .expect("có người 1");
    assert_eq!(party1.desired_version, 3, "phiên bản hiện tại của danh mục");
}

// ---- trạng thái đồng bộ -------------------------------------------------------------------------

/// đẩy xong thì `synced`; bản ghi đổi tiếp thì quay về `pending`
#[test]
fn mark_synced_then_a_newer_version_puts_the_row_back_to_pending() {
    let store = store_with_terminals(false);
    apply(&store, vec![party(7, 1)], "c1");

    store
        .mark_synced(&person_key("T1", 7), 1, NOW)
        .expect("không lỗi");
    assert_eq!(sync_state(&store, &person_key("T1", 7)), "synced");
    assert!(pending(&store).is_empty());

    apply(&store, vec![party(7, 2)], "c2");
    let rows = pending(&store);
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].desired_version, rows[0].pushed_version),
        (2, Some(1))
    );
}

/// đẩy bản cũ trong lúc bản ghi đã đổi tiếp thì chưa được coi là `synced`
#[test]
fn pushing_an_older_version_keeps_the_row_pending() {
    let store = store_with_terminals(false);
    apply(&store, vec![party(7, 1)], "c1");
    apply(&store, vec![party(7, 2)], "c2");

    store
        .mark_synced(&person_key("T1", 7), 1, NOW)
        .expect("không lỗi");

    assert_eq!(sync_state(&store, &person_key("T1", 7)), "pending");
}

/// lỗi thì lùi lịch: chưa đến hạn thì không có trong danh sách; đến hạn thì có; thử lại xong đi tiếp `failed -> pending -> synced`
#[test]
fn failed_rows_wait_until_due_and_can_then_be_synced() {
    let store = store_with_terminals(false);
    apply(&store, vec![party(7, 1)], "c1");
    let k = person_key("T1", 7);

    store
        .mark_sync_failed(
            &k,
            "máy tắt",
            SyncFailure::RetryAt(TimeMs(50_000)),
            TimeMs(10_000),
        )
        .expect("không lỗi");

    assert!(
        store
            .pending_sync(TimeMs(49_999), 10)
            .expect("không lỗi")
            .is_empty()
    );
    let due = store.pending_sync(TimeMs(50_000), 10).expect("không lỗi");
    assert_eq!((due.len(), due[0].attempts), (1, 1));
    store
        .mark_synced(&k, 1, TimeMs(50_100))
        .expect("failed -> synced đi qua pending");
    assert_eq!(sync_state(&store, &k), "synced");
}

/// quá số lần thì `dead` (rời danh sách việc); người vận hành gửi lại thì quay về
#[test]
fn dead_rows_leave_the_work_list_until_requeued() {
    let store = store_with_terminals(false);
    apply(&store, vec![party(7, 1)], "c1");
    let k = person_key("T1", 7);

    store
        .mark_sync_failed(&k, "máy hỏng", SyncFailure::Dead, TimeMs(10_000))
        .expect("pending -> dead đi qua failed");
    assert_eq!(sync_state(&store, &k), "dead");
    assert!(pending(&store).is_empty());

    let requeued = store.requeue_dead_sync(TimeMs(20_000)).expect("không lỗi");

    assert_eq!(requeued, 1);
    assert_eq!(pending(&store).len(), 1);
}

/// `synced -> failed` bị cấm; dòng lạ thì `NotFound`
#[test]
fn invalid_sync_transitions_and_unknown_rows_are_reported() {
    let store = store_with_terminals(false);
    apply(&store, vec![party(7, 1)], "c1");
    let k = person_key("T1", 7);
    store.mark_synced(&k, 1, NOW).expect("không lỗi");

    let conflict = store
        .mark_sync_failed(&k, "x", SyncFailure::RetryAt(TimeMs(1)), NOW)
        .expect_err("synced -> failed bị cấm");
    let missing = store
        .mark_synced(&person_key("T9", 9), 1, NOW)
        .expect_err("không có dòng");

    assert_eq!(conflict.kind(), ErrorKind::Conflict);
    assert_eq!(missing.kind(), ErrorKind::NotFound);
    assert_eq!(
        sync_state(&store, &k),
        "synced",
        "giao dịch hỏng được hoàn tác"
    );
}

// ---- dựng lệnh xuống máy ------------------------------------------------------------------------

fn row(record: SyncRecord, action: SyncAction) -> SyncRow {
    SyncRow {
        key: key("T1", record),
        action,
        desired_version: 1,
        pushed_version: None,
        attempts: 0,
    }
}

/// người, thẻ: lệnh thêm hoặc xóa đúng mã
#[test]
fn command_for_builds_person_and_card_commands() {
    let store = store_with_terminals(false);
    let mut with_validity = person(7, PartyKind::Driver, PartyStatus::Active);
    with_validity.valid_from = Some(TimeMs(1_000_000));
    apply(
        &store,
        vec![party_with(with_validity, 1), card(70, 7, "0001", 1)],
        "c1",
    );

    let person_upsert = store
        .command_for(&row(SyncRecord::Person(PartyId(7)), SyncAction::Upsert))
        .expect("không lỗi");
    let person_delete = store
        .command_for(&row(SyncRecord::Person(PartyId(7)), SyncAction::Delete))
        .expect("không lỗi");
    let card_upsert = store
        .command_for(&row(SyncRecord::Card(CredentialId(70)), SyncAction::Upsert))
        .expect("không lỗi");
    let card_delete = store
        .command_for(&row(SyncRecord::Card(CredentialId(70)), SyncAction::Delete))
        .expect("không lỗi");

    assert_eq!(
        person_upsert,
        Some(TerminalCommand::UpsertPerson {
            employee_no: "p7".to_string(),
            name: "Người 7".to_string(),
            valid_from: Some(TimeMs(1_000_000)),
            valid_to: None,
        })
    );
    assert_eq!(
        person_delete,
        Some(TerminalCommand::DeletePerson {
            employee_no: "p7".to_string()
        })
    );
    assert_eq!(
        card_upsert,
        Some(TerminalCommand::UpsertCard {
            employee_no: "p7".to_string(),
            card_no: "0001".to_string()
        })
    );
    assert_eq!(
        card_delete,
        Some(TerminalCommand::DeleteCard {
            card_no: "0001".to_string()
        })
    );
}

/// mặt: chưa có ảnh thì chưa dựng được lệnh (không phải lỗi); có ảnh thì dựng; xóa thì không cần ảnh
#[test]
fn command_for_a_face_needs_its_image_only_for_upsert() {
    let store = store_with_terminals(false);
    apply(
        &store,
        vec![
            party(7, 1),
            credential(71, 7, Method::Face, "p7", CredentialStatus::Active, 1),
        ],
        "c1",
    );
    let face = SyncRecord::Face(CredentialId(71));

    assert_eq!(
        store
            .command_for(&row(face, SyncAction::Upsert))
            .expect("không lỗi"),
        None,
        "chưa có ảnh"
    );
    assert_eq!(
        store
            .command_for(&row(face, SyncAction::Delete))
            .expect("không lỗi"),
        Some(TerminalCommand::DeleteFace {
            employee_no: "p7".to_string()
        })
    );

    apply(
        &store,
        vec![Change::Face(FaceRecord {
            credential_id: CredentialId(71),
            source: FaceSource::Url("http://server/face/p7.jpg".to_string()),
            version: 1,
        })],
        "c2",
    );
    assert_eq!(
        store
            .command_for(&row(face, SyncAction::Upsert))
            .expect("không lỗi"),
        Some(TerminalCommand::UpsertFace {
            employee_no: "p7".to_string(),
            image: FaceSource::Url("http://server/face/p7.jpg".to_string()),
        })
    );
}

/// ảnh dạng dữ liệu cũng giữ nguyên
#[test]
fn face_image_bytes_round_trip() {
    let store = store_with_terminals(false);
    apply(
        &store,
        vec![
            party(7, 1),
            credential(71, 7, Method::Face, "p7", CredentialStatus::Active, 1),
        ],
        "c1",
    );
    apply(
        &store,
        vec![Change::Face(FaceRecord {
            credential_id: CredentialId(71),
            source: FaceSource::Bytes(vec![0xFF, 0xD8, 0x00, 0x01]),
            version: 1,
        })],
        "c2",
    );

    let command = store
        .command_for(&row(SyncRecord::Face(CredentialId(71)), SyncAction::Upsert))
        .expect("không lỗi");

    assert_eq!(
        command,
        Some(TerminalCommand::UpsertFace {
            employee_no: "p7".to_string(),
            image: FaceSource::Bytes(vec![0xFF, 0xD8, 0x00, 0x01]),
        })
    );
}

/// bản ghi không còn thì `NotFound`
#[test]
fn command_for_a_missing_record_is_not_found() {
    let store = store_with_terminals(false);

    let error = store
        .command_for(&row(SyncRecord::Person(PartyId(404)), SyncAction::Upsert))
        .expect_err("không có");

    assert_eq!(error.kind(), ErrorKind::NotFound);
}

// ---- cấu hình trạm -----------------------------------------------------------------------------

/// đọc lại cấu hình trạm đã áp: mỗi trụ một phần tử, kèm cảm biến và máy chấm công
#[test]
fn station_config_returns_each_pump_with_its_sensor_and_terminal() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    apply(
        &store,
        vec![
            pump(1, 1),
            sensor(1001, 1, "COM1", 1),
            terminal("T1", 1, "192.168.1.1", 1),
            pump(2, 1), // chưa có cảm biến và máy chấm công
        ],
        "c1",
    );

    let config = store.station_config().expect("không lỗi");

    assert_eq!(config.len(), 2);
    assert_eq!(
        config[0].sensor.as_ref().map(|s| s.com_port.as_str()),
        Some("COM1")
    );
    let terminal = config[0].terminal.as_ref().expect("có máy chấm công");
    assert_eq!(terminal.password.expose(), "mat-khau-that");
    assert!(config[1].sensor.is_none() && config[1].terminal.is_none());
}

/// view station_config không có mật khẩu
#[test]
fn station_config_view_hides_terminal_password() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    apply(
        &store,
        vec![
            pump(1, 1),
            sensor(1001, 1, "COM1", 1),
            terminal("T1", 1, "192.168.1.1", 1),
        ],
        "c1",
    );

    let columns: Vec<String> = store
        .with_connection(|c| {
            let statement = c.prepare("SELECT * FROM station_config")?;
            Ok(statement
                .column_names()
                .into_iter()
                .map(str::to_string)
                .collect())
        })
        .expect("đọc cột");

    assert!(columns.contains(&"com_port".to_string()));
    assert!(
        !columns.iter().any(|c| c.contains("password")),
        "cột của view: {columns:?}"
    );
}

/// phát hiện trụ thiếu cảm biến hoặc máy chấm công
#[test]
fn station_config_issues_reports_pump_missing_sensor_or_terminal() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    apply(
        &store,
        vec![
            pump(1, 1),
            sensor(1001, 1, "COM1", 1),
            pump(2, 1),
            terminal("T2", 2, "192.168.1.2", 1),
        ],
        "c1",
    );

    let issues: Vec<(i64, String)> = store
        .with_connection(|c| {
            let mut statement = c.prepare(
                "SELECT pump_id, issue FROM station_config_issues ORDER BY pump_id, issue",
            )?;
            statement
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect()
        })
        .expect("đọc");

    assert_eq!(
        issues,
        vec![
            (1, "trụ chưa có máy chấm công".to_string()),
            (2, "trụ chưa có cảm biến".to_string()),
        ]
    );
}

/// một trụ một cảm biến (cảm biến mới của cùng trụ thay thế cái cũ, không thêm), một máy chấm công
#[test]
fn pump_has_at_most_one_sensor_and_one_terminal() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    apply(
        &store,
        vec![
            pump(1, 1),
            sensor(1001, 1, "COM1", 1),
            terminal("T1", 1, "192.168.1.1", 1),
        ],
        "c1",
    );

    apply(&store, vec![sensor(1002, 1, "COM2", 2)], "c2");
    // Trụ đã có máy: bản ghi vi phạm ràng buộc bị bỏ riêng, lô vẫn áp được (không chặn đồng bộ).
    store
        .apply(&batch(vec![terminal("T9", 1, "192.168.1.9", 1)], "c3"), NOW)
        .expect("lô vẫn áp được");
    let terminals: Vec<String> = store
        .with_connection(|c| {
            c.prepare("SELECT id FROM terminal")?
                .query_map([], |r| r.get(0))?
                .collect()
        })
        .expect("đọc máy");

    let sensors: Vec<(i64, String)> = store
        .with_connection(|c| {
            c.prepare("SELECT serial, com_port FROM sensor")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect()
        })
        .expect("đọc cảm biến");
    assert_eq!(sensors, vec![(1002, "COM2".to_string())]);
    assert_eq!(terminals, vec!["T1".to_string()]);
}

/// hai trụ cùng serial cảm biến (mặc định 1234) nhưng khác cổng COM là hợp lệ
#[test]
fn two_pumps_may_share_a_sensor_serial_on_different_com_ports() {
    let store = SqliteStore::open_in_memory().expect("mở DB");

    apply(
        &store,
        vec![
            pump(1, 1),
            sensor(1234, 1, "COM1", 1),
            pump(2, 1),
            sensor(1234, 2, "COM2", 1),
        ],
        "c1",
    );

    assert_eq!(count_rows(&store, "sensor"), 2);
}

/// COM trùng, địa chỉ máy chấm công trùng bị DB chặn
#[test]
fn com_port_and_terminal_address_are_unique() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    apply(
        &store,
        vec![
            pump(1, 1),
            sensor(1001, 1, "COM1", 1),
            terminal("T1", 1, "192.168.1.1", 1),
            pump(2, 1),
        ],
        "c1",
    );

    // Trùng COM hoặc trùng địa chỉ máy: bản ghi bị bỏ, không ghi vào DB và không làm hỏng lô.
    apply(&store, vec![sensor(1002, 2, "COM1", 1)], "c2");
    apply(&store, vec![terminal("T2", 2, "192.168.1.1", 1)], "c3");

    assert_eq!(count_rows(&store, "sensor"), 1);
    assert_eq!(count_rows(&store, "terminal"), 1);
}

/// gỡ trụ thì gỡ luôn cảm biến, máy chấm công và dòng đồng bộ của máy đó
#[test]
fn removing_a_pump_removes_its_sensor_terminal_and_sync_rows() {
    let store = store_with_terminals(true);
    apply(&store, vec![sensor(1001, 1, "COM1", 1), party(7, 1)], "c1");
    assert_eq!(pending(&store).len(), 2, "người 7 chờ đẩy xuống T1 và T2");

    let report = store
        .apply(
            &batch(vec![Change::Removed(Removed::Pump(PumpId(2)))], "c2"),
            NOW,
        )
        .expect("không lỗi");

    assert_eq!(report.applied, 1);
    assert_eq!(count_rows(&store, "pump"), 1);
    assert_eq!(count_rows(&store, "terminal"), 1);
    assert_eq!(pending(&store).len(), 1, "chỉ còn dòng của T1");
}

/// Hai trụ khai cùng địa chỉ máy chấm công: bản ghi trùng bị bỏ riêng, các thay đổi khác trong lô vẫn được áp và cursor vẫn dời.
#[test]
fn duplicate_terminal_address_is_skipped_without_blocking_the_batch() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    apply(
        &store,
        vec![pump(1, 1), terminal("T1", 1, "192.168.1.5", 1)],
        "c1",
    );

    apply(
        &store,
        vec![pump(2, 1), terminal("T2", 2, "192.168.1.5", 1), party(7, 1)],
        "c2",
    );

    let (terminals, parties): (i64, i64) = store
        .with_connection(|c| {
            Ok((
                c.query_row("SELECT COUNT(*) FROM terminal", [], |r| r.get(0))?,
                c.query_row("SELECT COUNT(*) FROM party", [], |r| r.get(0))?,
            ))
        })
        .expect("đếm");
    assert_eq!((terminals, parties), (1, 1));
    assert_eq!(
        store.cursor().expect("cursor"),
        Some(Cursor("c2".to_string()))
    );
}

/// người bị xóa trên server: đánh dấu ngưng, thu hồi thẻ và đặt lại việc đẩy để gỡ khỏi máy chấm công
#[test]
fn a_person_deleted_on_the_server_is_removed_from_the_terminals() {
    let store = store_with_terminals(false);
    apply(&store, vec![party(1, 1), card(10, 1, "C1", 1)], "c1");
    // Giả lập đã đẩy xong xuống máy.
    for row in pending(&store) {
        store
            .mark_synced(&row.key, row.desired_version, NOW)
            .expect("đã đẩy");
    }
    assert!(pending(&store).is_empty());

    apply(
        &store,
        vec![Change::Gone {
            kind: GoneKind::Party,
            cloud_id: "cp1".to_string(),
            version: 1,
        }],
        "c2",
    );

    let rows = pending(&store);
    let action = |record: SyncRecord| {
        rows.iter()
            .find(|r| r.key.record == record)
            .map(|r| r.action)
    };
    assert_eq!(
        action(SyncRecord::Person(PartyId(1))),
        Some(SyncAction::Delete)
    );
    assert_eq!(
        action(SyncRecord::Card(CredentialId(10))),
        Some(SyncAction::Delete)
    );

    // Làm lại không đổi gì (idempotent).
    let again = store
        .apply(
            &batch(
                vec![Change::Gone {
                    kind: GoneKind::Party,
                    cloud_id: "cp1".to_string(),
                    version: 1,
                }],
                "c3",
            ),
            NOW,
        )
        .expect("áp lại");
    assert_eq!(again.applied, 0);
}

/// trụ bị xóa trên server: gỡ khỏi cấu hình trạm cùng máy chấm công của nó
#[test]
fn a_pump_deleted_on_the_server_is_removed_with_its_terminal() {
    let store = store_with_terminals(false);
    assert_eq!(count_rows(&store, "pump"), 1);

    apply(
        &store,
        vec![Change::Gone {
            kind: GoneKind::Pump,
            cloud_id: "pump1".to_string(),
            version: 1,
        }],
        "c2",
    );

    assert_eq!(count_rows(&store, "pump"), 0);
    assert_eq!(count_rows(&store, "terminal"), 0);
}

/// bị cấm rồi bỏ cấm: thẻ phải được đẩy lại (máy đã xóa cả người lẫn thẻ lúc bị cấm)
#[test]
fn unblocking_a_person_requeues_their_card() {
    let store = store_with_terminals(false);
    apply(&store, vec![party(1, 1), card(10, 1, "C1", 1)], "c1");
    for row in pending(&store) {
        store
            .mark_synced(&row.key, row.desired_version, NOW)
            .expect("đã đẩy");
    }

    let blocked = person(1, PartyKind::Driver, PartyStatus::Blocked);
    apply(&store, vec![party_with(blocked, 2)], "c2");
    for row in pending(&store) {
        store
            .mark_synced(&row.key, row.desired_version, NOW)
            .expect("đã gỡ khỏi máy");
    }
    assert!(pending(&store).is_empty());

    apply(&store, vec![party(1, 3)], "c3");

    let rows = pending(&store);
    let action = |record: SyncRecord| {
        rows.iter()
            .find(|r| r.key.record == record)
            .map(|r| r.action)
    };
    assert_eq!(
        action(SyncRecord::Person(PartyId(1))),
        Some(SyncAction::Upsert)
    );
    assert_eq!(
        action(SyncRecord::Card(CredentialId(10))),
        Some(SyncAction::Upsert),
        "thẻ phải được thêm lại"
    );
}
