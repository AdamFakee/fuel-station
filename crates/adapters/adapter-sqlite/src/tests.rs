//! Unit test của `adapter-sqlite`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Test chưa viết có `#[ignore = "TODO: ..."]` và thân `panic!`: bỏ `ignore` mà quên viết thì test ĐỎ (không đạt giả).
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

use station_core::{
    Credential, CredentialId, CredentialStatus, ErrorKind, Method, PartyId, PartyKind, PartyStatus,
    PumpId, RejectReason, TerminalId, TimeMs,
};
use station_ports::audit_log::{
    AppendOutcome, AuditDecision, AuditEntry, AuditKind, AuditLog, TerminalStamp,
};
use station_ports::directory::Directory;
use station_ports::outbox_queue::{Failure, OutboxId, OutboxQueue};

use super::*;

/// Chạy một câu SQL (hoặc nhiều câu) trực tiếp, để dựng dữ liệu cho test.
fn exec(store: &SqliteStore, sql: &str) -> PortResult<()> {
    store.with_connection(|connection| connection.execute_batch(sql))
}

/// Thêm một người: `kind` là `driver` hoặc `vehicle`; `status` và hiệu lực (giây) tùy ý.
fn add_party(store: &SqliteStore, id: i64, kind: &str, status: &str, valid: (&str, &str)) {
    let (from, to) = valid;
    exec(
        store,
        &format!(
            "INSERT INTO party(id, code, kind, name, status, valid_from, valid_to, created_at, updated_at)
             VALUES ({id}, 'p{id}', '{kind}', 'Người {id}', '{status}', {from}, {to}, 0, 0)"
        ),
    )
    .expect("thêm party");
}

fn add_credential(
    store: &SqliteStore,
    id: i64,
    party: i64,
    kind: &str,
    method: &str,
    code: &str,
    status: &str,
) {
    exec(
        store,
        &format!(
            "INSERT INTO credential(id, party_id, party_kind, method, external_id, status, created_at)
             VALUES ({id}, {party}, '{kind}', '{method}', '{code}', '{status}', 0)"
        ),
    )
    .expect("thêm credential");
}

fn card(code: &str) -> Credential {
    Credential {
        method: Method::Card,
        external_id: code.to_string(),
    }
}

/// chạy mọi migration trên DB trống
#[test]
fn migration_applies_cleanly_on_empty_database() {
    let store = SqliteStore::open_in_memory().expect("mở DB trong bộ nhớ");

    let version: u32 = store
        .with_connection(|c| c.query_row("PRAGMA user_version", [], |row| row.get(0)))
        .expect("đọc phiên bản");
    let tables: i64 = store
        .with_connection(|c| {
            c.query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name IN ('party', 'credential', 'sale', 'outbox')",
                [],
                |row| row.get(0),
            )
        })
        .expect("đếm bảng");

    assert_eq!(version, 6);
    assert_eq!(tables, 4);
}

/// nâng cấp từ DB cũ (phiên bản 5, đồng bộ theo từng bản ghi) có dữ liệu: dòng đồng bộ của thẻ và mặt bị xóa, mọi dòng người về `pending`
/// với dấu vân tay trống (kể cả dòng đã `synced`, `dead`), để chu kỳ đầu tiên đẩy lại TOÀN BỘ người xuống máy; dữ liệu danh mục giữ nguyên
#[test]
fn migration_6_drops_credential_sync_rows_and_requeues_every_person() {
    let mut connection = Connection::open_in_memory().expect("mở kết nối");
    connection
        .execute_batch("PRAGMA foreign_keys = ON;")
        .expect("bật khóa ngoại");
    // Dựng DB đúng như bản cũ: chỉ các migration 1 đến 5.
    for sql in [
        include_str!("../migrations/0001_init.sql"),
        include_str!("../migrations/0002_face_image.sql"),
        include_str!("../migrations/0003_party_allowed_here.sql"),
        include_str!("../migrations/0004_sensor_identity.sql"),
        include_str!("../migrations/0005_drop_party_allowed_here.sql"),
    ] {
        connection.execute_batch(sql).expect("áp migration cũ");
    }
    connection
        .execute_batch("PRAGMA user_version = 5;")
        .expect("đặt phiên bản");
    connection
        .execute_batch(
            "INSERT INTO pump(id, name, updated_at) VALUES (1, 'Trụ 1', 0);
             INSERT INTO terminal(id, pump_id, host, port, https, username, password, updated_at) VALUES ('T1', 1, '192.168.1.1', 80, 0, 'a', 'b', 0);
             INSERT INTO party(id, code, kind, name, status, created_at, updated_at, version) VALUES
               (1, 'p1', 'driver', 'Một', 'active', 0, 0, 3), (2, 'p2', 'driver', 'Hai', 'blocked', 0, 0, 2), (3, 'p3', 'driver', 'Ba', 'active', 0, 0, 1);
             INSERT INTO credential(id, party_id, party_kind, method, external_id, status, created_at, version) VALUES
               (10, 1, 'driver', 'card', 'C1', 'active', 0, 2), (11, 1, 'driver', 'face', 'p1', 'active', 0, 1);
             INSERT INTO terminal_sync(terminal_id, kind, ref_id, desired_version, pushed_version, state, attempts, next_attempt_at, last_error, updated_at) VALUES
               ('T1', 'party', 1, 3, 3, 'synced', 0, 0, NULL, 5),
               ('T1', 'party', 2, 2, 0, 'pending', 0, 0, NULL, 5),
               ('T1', 'credential', 10, 2, 2, 'synced', 0, 0, NULL, 5),
               ('T1', 'credential', 11, 1, 0, 'failed', 2, 99999, 'lỗi', 5);
             INSERT INTO terminal_sync(terminal_id, kind, ref_id, desired_version, pushed_version, state, attempts, next_attempt_at, last_error, updated_at) VALUES
               ('T1', 'party', 3, 1, 0, 'failed', 3, 99999, 'máy từ chối', 5);
             UPDATE terminal_sync SET state = 'dead' WHERE ref_id = 3 AND kind = 'party';",
        )
        .expect("dựng dữ liệu cũ");

    migrations::apply(&mut connection).expect("nâng cấp");

    let version: u32 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("đọc phiên bản");
    let kinds: i64 = connection
        .query_row(
            "SELECT count(*) FROM terminal_sync WHERE kind <> 'party'",
            [],
            |row| row.get(0),
        )
        .expect("đếm");
    type SyncRow = (i64, String, Option<String>, i64, i64, Option<String>);
    let rows: Vec<SyncRow> = connection
        .prepare(
            "SELECT ref_id, state, pushed_fingerprint, pushed_version, attempts, last_error FROM terminal_sync ORDER BY ref_id",
        )
        .expect("chuẩn bị")
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
            ))
        })
        .expect("đọc")
        .collect::<Result<_, _>>()
        .expect("thu");
    let (parties, credentials): (i64, i64) = (
        connection
            .query_row("SELECT count(*) FROM party", [], |row| row.get(0))
            .expect("đếm"),
        connection
            .query_row("SELECT count(*) FROM credential", [], |row| row.get(0))
            .expect("đếm"),
    );

    assert_eq!(version, 6);
    assert_eq!(kinds, 0, "dòng đồng bộ của thẻ và mặt bị xóa");
    assert_eq!(
        rows,
        vec![
            (1, "pending".to_string(), None, 0, 0, None),
            (2, "pending".to_string(), None, 0, 0, None),
            (3, "pending".to_string(), None, 0, 0, None),
        ],
        "mọi người pending, dấu vân tay trống, bộ đếm lỗi làm lại"
    );
    assert_eq!((parties, credentials), (3, 2), "danh mục giữ nguyên");
}

/// áp lại migration trên DB đã áp thì không làm gì (không lỗi, không đổi phiên bản)
#[test]
fn migration_is_idempotent() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    let mut connection = Connection::open_in_memory().expect("mở kết nối");
    migrations::apply(&mut connection).expect("áp lần 1");

    migrations::apply(&mut connection).expect("áp lần 2");

    let version: u32 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .expect("đọc phiên bản");
    assert_eq!(version, 6);
    drop(store);
}

/// ràng buộc xe chỉ có thẻ
#[test]
fn vehicle_cannot_have_face_or_fingerprint_credential() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    add_party(&store, 1, "vehicle", "active", ("NULL", "NULL"));

    let face = exec(
        &store,
        "INSERT INTO credential(id, party_id, party_kind, method, external_id, status, created_at)
         VALUES (1, 1, 'vehicle', 'face', 'x', 'active', 0)",
    )
    .expect_err("xe không được có mặt");

    assert_eq!(face.kind(), ErrorKind::Conflict);
    add_credential(&store, 2, 1, "vehicle", "card", "0001", "active"); // thẻ thì được
}

/// trùng mã đang hiệu lực bị chặn, thu hồi rồi dùng lại được
#[test]
fn active_credential_code_is_unique_but_reusable_after_revoke() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    add_party(&store, 1, "driver", "active", ("NULL", "NULL"));
    add_party(&store, 2, "driver", "active", ("NULL", "NULL"));
    add_credential(&store, 1, 1, "driver", "card", "0001", "active");

    let duplicate = exec(
        &store,
        "INSERT INTO credential(id, party_id, party_kind, method, external_id, status, created_at)
         VALUES (2, 2, 'driver', 'card', '0001', 'active', 0)",
    )
    .expect_err("trùng mã đang hiệu lực");
    exec(
        &store,
        "UPDATE credential SET status = 'revoked' WHERE id = 1",
    )
    .expect("thu hồi");
    add_credential(&store, 2, 2, "driver", "card", "0001", "active"); // dùng lại được

    assert_eq!(duplicate.kind(), ErrorKind::Conflict);
}

// ---- Directory ---------------------------------------------------------------------------------

/// tìm thấy: trả người kèm trạng thái, giờ đổi từ giây sang mili giây
#[test]
fn directory_resolves_a_known_card_and_converts_seconds_to_milliseconds() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    add_party(&store, 7, "driver", "active", ("1000", "2000"));
    add_credential(&store, 70, 7, "driver", "card", "0001", "active");

    let resolved = store
        .resolve(&card("0001"))
        .expect("không lỗi")
        .expect("tìm thấy");

    assert_eq!(resolved.person.id, PartyId(7));
    assert_eq!(resolved.person.kind, PartyKind::Driver);
    assert_eq!(resolved.person.status, PartyStatus::Active);
    assert_eq!(resolved.person.valid_from, Some(TimeMs(1_000_000)));
    assert_eq!(resolved.person.valid_to, Some(TimeMs(2_000_000)));
    assert_eq!(resolved.credential_id, CredentialId(70));
    assert_eq!(resolved.credential_status, CredentialStatus::Active);
}

/// không có thì `Ok(None)`, không phải lỗi; cùng mã nhưng khác cách xác thực cũng là không có
#[test]
fn directory_returns_none_for_unknown_credential_or_other_method() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    add_party(&store, 7, "driver", "active", ("NULL", "NULL"));
    add_credential(&store, 70, 7, "driver", "card", "0001", "active");

    assert_eq!(store.resolve(&card("9999")).expect("không lỗi"), None);
    let face_with_same_code = Credential {
        method: Method::Face,
        external_id: "0001".to_string(),
    };
    assert_eq!(
        store.resolve(&face_with_same_code).expect("không lỗi"),
        None
    );
}

/// credential đã thu hồi vẫn được trả về (để luật từ chối đúng lý do); người bị cấm cũng vậy
#[test]
fn directory_still_returns_revoked_credentials_and_blocked_people() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    add_party(&store, 7, "driver", "blocked", ("NULL", "NULL"));
    add_credential(&store, 70, 7, "driver", "card", "0001", "revoked");

    let resolved = store
        .resolve(&card("0001"))
        .expect("không lỗi")
        .expect("vẫn trả về");

    assert_eq!(resolved.credential_status, CredentialStatus::Revoked);
    assert_eq!(resolved.person.status, PartyStatus::Blocked);
}

/// mã số đã được cấp lại cho người khác: trả credential đang hiệu lực, không phải bản đã thu hồi
#[test]
fn directory_prefers_the_active_credential_when_a_code_was_reissued() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    add_party(&store, 1, "driver", "active", ("NULL", "NULL"));
    add_party(&store, 2, "driver", "active", ("NULL", "NULL"));
    add_credential(&store, 10, 1, "driver", "card", "0001", "revoked");
    add_credential(&store, 20, 2, "driver", "card", "0001", "active");

    let resolved = store
        .resolve(&card("0001"))
        .expect("không lỗi")
        .expect("tìm thấy");

    assert_eq!(resolved.person.id, PartyId(2));
    assert_eq!(resolved.credential_status, CredentialStatus::Active);
}

/// dữ liệu hỏng (giá trị lạ trong DB) là lỗi, không đoán
#[test]
fn directory_reports_invalid_data_for_unknown_status_values() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    add_party(&store, 7, "driver", "active", ("NULL", "NULL"));
    add_credential(&store, 70, 7, "driver", "card", "0001", "active");
    // Tắt CHECK để mô phỏng DB bị sửa tay.
    exec(
        &store,
        "PRAGMA ignore_check_constraints = ON; UPDATE party SET status = 'lạ' WHERE id = 7;",
    )
    .expect("sửa tay");

    let error = store.resolve(&card("0001")).expect_err("dữ liệu hỏng");

    assert_eq!(error.kind(), ErrorKind::InvalidData);
}

// ---- AuditLog ----------------------------------------------------------------------------------

fn credential_entry(serial: Option<u64>) -> AuditEntry {
    let mut entry = AuditEntry::new(TimeMs(1_000), AuditKind::Credential);
    entry.pump = Some(PumpId(1));
    entry.terminal = Some(TerminalStamp {
        terminal: TerminalId::new("T1"),
        serial,
        time: Some("2026-11-20T10:00:00+07:00".to_string()),
    });
    entry.credential = Some(card("0001"));
    entry.decision = Some(AuditDecision::Reject);
    entry.reason = Some(RejectReason::Unknown);
    entry
}

fn count_rows(store: &SqliteStore, table: &str) -> i64 {
    store
        .with_connection(|c| {
            c.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        })
        .expect("đếm dòng")
}

/// ghi đủ trường và đọc lại đúng
#[test]
fn audit_log_appends_an_entry_with_all_fields() {
    let store = SqliteStore::open_in_memory().expect("mở DB");

    let outcome = store
        .append(&credential_entry(Some(42)))
        .expect("không lỗi");

    assert_eq!(outcome, AppendOutcome::Appended);
    let (kind, terminal, serial, method, decision, reason, at): (String, String, i64, String, String, String, i64) = store
        .with_connection(|c| {
            c.query_row(
                "SELECT kind, terminal_id, terminal_serial, method, decision, reason, at_ms FROM auth_log",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
            )
        })
        .expect("đọc dòng");
    assert_eq!(
        (
            kind.as_str(),
            terminal.as_str(),
            serial,
            method.as_str(),
            decision.as_str(),
            reason.as_str(),
            at
        ),
        ("credential", "T1", 42, "card", "reject", "Unknown", 1_000)
    );
}

/// cùng một sự kiện của máy chỉ ghi một lần; khác số thứ tự thì ghi
#[test]
fn audit_log_ignores_the_same_terminal_event_but_not_a_different_one() {
    let store = SqliteStore::open_in_memory().expect("mở DB");

    let first = store
        .append(&credential_entry(Some(42)))
        .expect("không lỗi");
    let again = store
        .append(&credential_entry(Some(42)))
        .expect("không lỗi");
    let other = store
        .append(&credential_entry(Some(43)))
        .expect("không lỗi");

    assert_eq!(first, AppendOutcome::Appended);
    assert_eq!(again, AppendOutcome::Duplicate);
    assert_eq!(other, AppendOutcome::Appended);
    assert_eq!(count_rows(&store, "auth_log"), 2);
}

/// dòng không có số thứ tự của máy (ghép cặp, mở khóa...) không bao giờ bị coi là trùng
#[test]
fn audit_log_never_deduplicates_entries_without_a_terminal_serial() {
    let store = SqliteStore::open_in_memory().expect("mở DB");

    store.append(&credential_entry(None)).expect("không lỗi");
    store.append(&credential_entry(None)).expect("không lỗi");
    store
        .append(&AuditEntry::new(TimeMs(2_000), AuditKind::UnlockRequested))
        .expect("không lỗi");

    assert_eq!(count_rows(&store, "auth_log"), 3);
}

/// mọi loại dòng và mọi lý do đều qua được ràng buộc CHECK của DB
#[test]
fn audit_log_accepts_every_kind_and_reject_reason() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    for kind in [
        AuditKind::Credential,
        AuditKind::PairFormed,
        AuditKind::PairExpired,
        AuditKind::UnlockRequested,
        AuditKind::UnlockOk,
        AuditKind::UnlockFailed,
    ] {
        store
            .append(&AuditEntry::new(TimeMs(1), kind))
            .expect("loại dòng hợp lệ");
    }
    for reason in [
        RejectReason::Unknown,
        RejectReason::Blocked,
        RejectReason::Expired,
        RejectReason::NotYetValid,
        RejectReason::WrongKind,
        RejectReason::DirectoryError,
    ] {
        let mut entry = AuditEntry::new(TimeMs(1), AuditKind::PairExpired);
        entry.decision = Some(AuditDecision::Reject);
        entry.reason = Some(reason);
        store.append(&entry).expect("lý do hợp lệ");
    }

    assert_eq!(count_rows(&store, "auth_log"), 12);
}

/// không sửa được dòng đã ghi
#[test]
fn auth_log_is_append_only() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    store.append(&credential_entry(Some(1))).expect("không lỗi");

    let update = exec(&store, "UPDATE auth_log SET reason = 'Blocked'").expect_err("append-only");

    assert_eq!(update.kind(), ErrorKind::Conflict);
}

// ---- OutboxQueue -------------------------------------------------------------------------------

fn add_outbox(store: &SqliteStore, key: &str, next_attempt_at: i64) {
    exec(
        store,
        &format!(
            "INSERT INTO outbox(idempotency_key, topic, payload, created_at, next_attempt_at)
             VALUES ('{key}', 'sale.completed', '{{}}', 0, {next_attempt_at})"
        ),
    )
    .expect("thêm outbox");
}

fn due_keys(store: &SqliteStore, now: u64, limit: usize) -> Vec<String> {
    store
        .due(TimeMs(now), limit)
        .expect("không lỗi")
        .into_iter()
        .map(|row| row.idempotency_key)
        .collect()
}

/// lấy theo thứ tự id, tôn trọng `limit`, bỏ dòng chưa đến hạn
#[test]
fn outbox_returns_due_pending_rows_in_id_order_up_to_the_limit() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    add_outbox(&store, "a", 0);
    add_outbox(&store, "b", 0);
    add_outbox(&store, "c", 5_000); // chưa đến hạn
    add_outbox(&store, "d", 0);

    assert_eq!(due_keys(&store, 100, 10), vec!["a", "b", "d"]);
    assert_eq!(due_keys(&store, 100, 2), vec!["a", "b"]);
    assert_eq!(due_keys(&store, 5_000, 10), vec!["a", "b", "c", "d"]);
}

/// dòng lỗi bị lùi lịch không chặn dòng sau, và số lần thử tăng
#[test]
fn outbox_failed_row_is_postponed_without_blocking_later_rows() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    add_outbox(&store, "a", 0);
    add_outbox(&store, "b", 0);
    let first = store.due(TimeMs(0), 1).expect("không lỗi").remove(0);

    store
        .mark_failed(
            first.id,
            "mất mạng",
            Failure::RetryAt(TimeMs(9_000)),
            TimeMs(10),
        )
        .expect("không lỗi");

    assert_eq!(due_keys(&store, 100, 10), vec!["b"]);
    let later = store.due(TimeMs(9_000), 10).expect("không lỗi");
    assert_eq!(
        later.iter().map(|r| r.attempts).collect::<Vec<_>>(),
        vec![1, 0]
    );
}

/// đã gửi thì không lấy lại
#[test]
fn outbox_sent_rows_are_not_due_again() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    add_outbox(&store, "a", 0);
    add_outbox(&store, "b", 0);
    let first = store.due(TimeMs(0), 1).expect("không lỗi").remove(0);

    store.mark_sent(first.id, TimeMs(50)).expect("không lỗi");

    assert_eq!(due_keys(&store, 100, 10), vec!["b"]);
}

/// bỏ cuộc thì `dead` (không còn đến hạn); người vận hành gửi lại thì quay về hàng đợi
#[test]
fn outbox_dead_rows_leave_the_queue_until_requeued() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    add_outbox(&store, "a", 0);
    let row = store.due(TimeMs(0), 1).expect("không lỗi").remove(0);
    store
        .mark_failed(row.id, "cloud từ chối", Failure::GiveUp, TimeMs(10))
        .expect("không lỗi");
    assert!(due_keys(&store, 999_999, 10).is_empty());

    store
        .requeue_dead(row.id, TimeMs(2_000))
        .expect("không lỗi");

    assert_eq!(due_keys(&store, 2_000, 10), vec!["a"]);
}

/// dòng đã gửi là trạng thái cuối và nội dung không sửa được
#[test]
fn outbox_sent_rows_are_final_and_content_immutable() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    add_outbox(&store, "a", 0);
    let row = store.due(TimeMs(0), 1).expect("không lỗi").remove(0);
    store.mark_sent(row.id, TimeMs(50)).expect("không lỗi");

    let back_to_pending =
        exec(&store, "UPDATE outbox SET status = 'pending'").expect_err("sent là cuối");
    let edit_payload =
        exec(&store, "UPDATE outbox SET payload = '{\"x\":1}'").expect_err("nội dung bất biến");
    let failed_after_sent = store
        .mark_failed(row.id, "x", Failure::GiveUp, TimeMs(60))
        .expect_err("đã gửi rồi");

    assert_eq!(back_to_pending.kind(), ErrorKind::Conflict);
    assert_eq!(edit_payload.kind(), ErrorKind::Conflict);
    assert_eq!(failed_after_sent.kind(), ErrorKind::Conflict);
}

/// dòng lạ thì `NotFound`; gửi lại dòng không phải `dead` thì `Conflict`
#[test]
fn outbox_reports_not_found_and_conflict_distinctly() {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    add_outbox(&store, "a", 0);
    let row = store.due(TimeMs(0), 1).expect("không lỗi").remove(0);

    let missing = store
        .mark_sent(OutboxId(999), TimeMs(1))
        .expect_err("không có");
    let missing_fail = store
        .mark_failed(OutboxId(999), "x", Failure::GiveUp, TimeMs(1))
        .expect_err("không có");
    let not_dead = store
        .requeue_dead(row.id, TimeMs(1))
        .expect_err("không phải dead");

    assert_eq!(missing.kind(), ErrorKind::NotFound);
    assert_eq!(missing_fail.kind(), ErrorKind::NotFound);
    assert_eq!(not_dead.kind(), ErrorKind::Conflict);
}

// ---- các nhóm test lớn tách ra file riêng (tests/*.rs) ---------------------------------------------

mod party_repo;
mod sales_store;

/// chạy bộ test hợp đồng của station-testkit
#[test]
#[ignore = "TODO: viết test này (cần station-testkit)"]
fn passes_directory_contract_suite() {
    panic!("chưa viết test này: bỏ #[ignore] thì phải viết thân test");
}
