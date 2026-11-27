//! Test của `PartyRepo` trên SQLite: áp thay đổi, cursor, cấu hình trạm và các dòng đồng bộ xuống máy chấm công (mỗi dòng là MỘT NGƯỜI trên một máy).

use station_core::{
    CredentialId, CredentialStatus, ErrorKind, Method, PartyId, PartyKind, PartyStatus, Person,
    PumpId, Secret, SensorSerial, TerminalId, TerminalPerson, TimeMs,
};
use station_ports::master_data_source::{
    Change, CredentialRecord, Cursor, FaceRecord, FaceSource, GoneKind, PartyRecord, PullBatch,
    PumpRecord, Removed, SensorRecord, TerminalRecord,
};
use station_ports::party_repo::{PartyRepo, SyncFailure, SyncKey, SyncRow};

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
        resync_seq: 0,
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
fn person_key(terminal: &str, id: i64) -> SyncKey {
    SyncKey {
        terminal: TerminalId::new(terminal),
        party: PartyId(id),
    }
}

fn sync_state(store: &SqliteStore, k: &SyncKey) -> String {
    store
        .with_connection(|c| {
            c.query_row(
                "SELECT state FROM terminal_sync WHERE terminal_id = ?1 AND kind = 'party' AND ref_id = ?2",
                rusqlite::params![k.terminal.as_str(), k.party.0],
                |r| r.get(0),
            )
        })
        .expect("đọc trạng thái đồng bộ")
}

/// Giả lập một chu kỳ đẩy thành công: mọi dòng đang chờ được đánh dấu đã đẩy với dấu vân tay `fingerprint`.
fn sync_everything(store: &SqliteStore, fingerprint: &str) {
    for row in pending(store) {
        store
            .mark_synced(&row.key, fingerprint, row.generation, NOW)
            .expect("đã đẩy");
    }
}

/// Các người đang chờ đẩy xuống máy `terminal` (mã người, theo thứ tự).
fn pending_parties(store: &SqliteStore, terminal: &str) -> Vec<i64> {
    pending(store)
        .into_iter()
        .filter(|r| r.key.terminal.as_str() == terminal)
        .map(|r| r.key.party.0)
        .collect()
}

fn state_of(store: &SqliteStore, id: i64) -> TerminalPerson {
    store
        .person_state(PartyId(id))
        .expect("đọc trạng thái người")
}

fn revoked_card(id: i64, party: i64, code: &str, version: u64) -> Change {
    credential(
        id,
        party,
        Method::Card,
        code,
        CredentialStatus::Revoked,
        version,
    )
}

fn face_credential(id: i64, party: i64, status: CredentialStatus, version: u64) -> Change {
    credential(
        id,
        party,
        Method::Face,
        &format!("p{party}"),
        status,
        version,
    )
}

fn face_image(credential: i64, url: &str, version: u64) -> Change {
    Change::Face(FaceRecord {
        credential_id: CredentialId(credential),
        source: FaceSource::Url(url.to_string()),
        version,
    })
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
            .all(|r| r.key.party == PartyId(7) && r.pushed_fingerprint.is_none())
    );
}

/// version cũ không ghi đè bản mới, và không làm đồng bộ lại vô ích
#[test]
fn stale_version_does_not_overwrite_newer() {
    let store = store_with_terminals(false);
    let newer = party_with(person(7, PartyKind::Driver, PartyStatus::Active), 5);
    apply(&store, vec![newer], "c1");
    sync_everything(&store, "fp");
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

// ---- đơn vị đồng bộ là người, và máy chấm công mới ----------------------------------------------

/// thẻ và mặt không có dòng đồng bộ riêng: mỗi máy chỉ có đúng một dòng cho mỗi người
#[test]
fn only_people_have_sync_rows_never_credentials() {
    let store = store_with_terminals(true);

    apply(
        &store,
        vec![
            party(1, 1),
            party(2, 1),
            card(10, 1, "C1", 1),
            face_credential(11, 1, CredentialStatus::Active, 1),
            face_image(11, "http://server/face/p1.jpg", 1),
            revoked_card(12, 2, "C2", 2),
        ],
        "c1",
    );

    assert_eq!(count_rows(&store, "terminal_sync"), 4, "2 người x 2 máy");
    assert_eq!(
        store
            .with_connection(|c| c.query_row(
                "SELECT count(*) FROM terminal_sync WHERE kind <> 'party'",
                [],
                |r| r.get::<_, i64>(0)
            ))
            .expect("đếm"),
        0
    );
}

/// trạng thái mong muốn của người: các thẻ đang hoạt động (đã sắp, thẻ thu hồi không có), tên, mã nhân viên, hiệu lực
#[test]
fn person_state_lists_the_active_cards_sorted_and_skips_revoked_ones() {
    let store = store_with_terminals(false);
    let mut with_validity = person(7, PartyKind::Driver, PartyStatus::Active);
    with_validity.valid_from = Some(TimeMs(1_000_000));
    apply(
        &store,
        vec![
            party_with(with_validity, 1),
            card(71, 7, "0002", 1),
            card(70, 7, "0001", 1),
            revoked_card(72, 7, "OLD", 2),
        ],
        "c1",
    );

    let state = state_of(&store, 7);

    assert_eq!(state.cards, vec!["0001".to_string(), "0002".to_string()]);
    assert_eq!(
        (
            state.code.as_str(),
            state.name.as_str(),
            state.status,
            state.valid_from,
            state.valid_to
        ),
        (
            "p7",
            "Người 7",
            PartyStatus::Active,
            Some(TimeMs(1_000_000)),
            None
        )
    );
    assert_eq!(state.face, None);
}

/// người bị cấm hoặc ngưng: trạng thái nói đúng (sync-planner sẽ chỉ xóa người); thẻ của họ vẫn đọc được nhưng không còn quan trọng
#[test]
fn person_state_reports_the_status_of_a_blocked_or_inactive_person() {
    let store = store_with_terminals(false);
    apply(
        &store,
        vec![
            party_with(person(5, PartyKind::Driver, PartyStatus::Blocked), 1),
            party_with(person(6, PartyKind::Driver, PartyStatus::Inactive), 1),
            card(50, 5, "C", 1),
        ],
        "c1",
    );

    assert_eq!(state_of(&store, 5).status, PartyStatus::Blocked);
    assert_eq!(state_of(&store, 6).status, PartyStatus::Inactive);
}

/// mặt đang hoạt động: lấy mặt mới nhất, kèm phiên bản của credential và của ảnh (ảnh chưa về thì `None`); mặt đã thu hồi không tính
#[test]
fn person_state_takes_the_newest_active_face_with_its_image_version() {
    let store = store_with_terminals(false);
    apply(
        &store,
        vec![
            party(7, 1),
            face_credential(71, 7, CredentialStatus::Revoked, 2),
            face_credential(72, 7, CredentialStatus::Active, 4),
        ],
        "c1",
    );

    let without_image = state_of(&store, 7).face.expect("có mặt");
    apply(&store, vec![face_image(72, "http://s/a.jpg", 3)], "c2");
    let with_image = state_of(&store, 7).face.expect("có mặt");

    assert_eq!(without_image.credential, CredentialId(72));
    assert_eq!(without_image.version, 4);
    assert_eq!(without_image.image_version, None);
    assert_eq!(with_image.image_version, Some(3));
}

/// người không còn mặt nào đang hoạt động thì không có mặt trong trạng thái (gỡ ảnh trên admin)
#[test]
fn person_state_has_no_face_when_the_only_face_is_revoked() {
    let store = store_with_terminals(false);
    apply(
        &store,
        vec![
            party(7, 1),
            face_credential(71, 7, CredentialStatus::Revoked, 2),
        ],
        "c1",
    );

    assert_eq!(state_of(&store, 7).face, None);
}

/// vân tay chưa đồng bộ được: không vào trạng thái mong muốn và không làm ai phải đẩy lại
#[test]
fn fingerprint_credentials_are_ignored_by_person_state_and_do_not_requeue_anyone() {
    let store = store_with_terminals(false);
    apply(&store, vec![party(1, 1), card(10, 1, "C", 1)], "c1");
    sync_everything(&store, "fp");
    let before = state_of(&store, 1);

    apply(
        &store,
        vec![credential(
            11,
            1,
            Method::Fingerprint,
            "p1",
            CredentialStatus::Active,
            1,
        )],
        "c2",
    );

    assert!(pending(&store).is_empty());
    assert_eq!(state_of(&store, 1), before);
}

/// người không có trong danh mục thì `NotFound`
#[test]
fn person_state_of_a_missing_person_is_not_found() {
    let store = store_with_terminals(false);

    let error = store.person_state(PartyId(404)).expect_err("không có");

    assert_eq!(error.kind(), ErrorKind::NotFound);
}

// ---- đổi gì thì ai phải đẩy lại ----------------------------------------------------------------------

/// thêm thẻ, thu hồi thẻ, đổi mặt, đổi ảnh: người sở hữu quay về `pending` trên MỌI máy (người khác thì không)
#[test]
fn a_credential_or_face_change_puts_only_its_owner_back_to_pending_on_every_terminal() {
    let store = store_with_terminals(true);
    apply(
        &store,
        vec![party(1, 1), party(2, 1), card(10, 1, "C1", 1)],
        "c1",
    );
    sync_everything(&store, "fp");
    assert!(pending(&store).is_empty());

    let steps: Vec<(&str, Vec<Change>)> = vec![
        ("thẻ mới", vec![card(11, 1, "C2", 1)]),
        ("thu hồi thẻ", vec![revoked_card(10, 1, "C1", 2)]),
        (
            "mặt mới",
            vec![face_credential(12, 1, CredentialStatus::Active, 1)],
        ),
        ("ảnh mới", vec![face_image(12, "http://s/b.jpg", 1)]),
        (
            "gỡ mặt",
            vec![face_credential(12, 1, CredentialStatus::Revoked, 2)],
        ),
    ];
    for (what, changes) in steps {
        apply(&store, changes, "cx");

        assert_eq!(pending_parties(&store, "T1"), vec![1], "{what}: T1");
        assert_eq!(pending_parties(&store, "T2"), vec![1], "{what}: T2");
        sync_everything(&store, "fp");
    }
}

/// credential đổi chủ (cùng mã credential, sang người khác): cả chủ cũ lẫn chủ mới đều phải đẩy lại
#[test]
fn a_credential_moved_to_another_person_requeues_both_people() {
    let store = store_with_terminals(false);
    apply(
        &store,
        vec![party(5, 1), party(6, 1), card(50, 5, "C", 1)],
        "c1",
    );
    sync_everything(&store, "fp");

    apply(&store, vec![card(50, 6, "C", 2)], "c2");

    assert_eq!(pending_parties(&store, "T1"), vec![5, 6]);
    assert!(state_of(&store, 5).cards.is_empty());
    assert_eq!(state_of(&store, 6).cards, vec!["C".to_string()]);
}

/// thu hồi rồi cấp lại đúng số thẻ đó: số thẻ vẫn có trong trạng thái mong muốn (lệnh xóa thẻ không còn nằm riêng để va vào lệnh thêm)
#[test]
fn reissuing_the_same_card_number_keeps_it_in_the_person_state() {
    let store = store_with_terminals(false);
    apply(
        &store,
        vec![
            party(5, 1),
            revoked_card(50, 5, "C", 2),
            card(51, 5, "C", 1),
        ],
        "c1",
    );

    assert_eq!(state_of(&store, 5).cards, vec!["C".to_string()]);
}

/// chuyển số thẻ từ người này sang người khác: người cũ hết thẻ, người mới có; cả hai đều chờ đẩy
#[test]
fn moving_a_card_number_to_another_person_updates_both_states() {
    let store = store_with_terminals(false);
    apply(
        &store,
        vec![
            party(5, 1),
            party(6, 1),
            revoked_card(50, 5, "C", 2),
            card(51, 6, "C", 1),
        ],
        "c1",
    );

    assert!(state_of(&store, 5).cards.is_empty());
    assert_eq!(state_of(&store, 6).cards, vec!["C".to_string()]);
    assert_eq!(pending_parties(&store, "T1"), vec![5, 6]);
}

/// bị cấm rồi bỏ cấm: người quay về `pending` mỗi lần đổi trạng thái; không cần nhớ phiên bản đã đẩy của thẻ hay mặt
#[test]
fn blocking_and_unblocking_a_person_puts_them_back_to_pending_each_time() {
    let store = store_with_terminals(false);
    apply(&store, vec![party(1, 1), card(10, 1, "C1", 1)], "c1");
    sync_everything(&store, "active");

    apply(
        &store,
        vec![party_with(
            person(1, PartyKind::Driver, PartyStatus::Blocked),
            2,
        )],
        "c2",
    );
    assert_eq!(pending_parties(&store, "T1"), vec![1]);
    assert_eq!(state_of(&store, 1).status, PartyStatus::Blocked);
    sync_everything(&store, "blocked");

    apply(&store, vec![party(1, 3)], "c3");

    let row = pending(&store).into_iter().next().expect("chờ đẩy lại");
    assert_eq!(state_of(&store, 1).status, PartyStatus::Active);
    assert_eq!(state_of(&store, 1).cards, vec!["C1".to_string()]);
    assert_eq!(
        row.pushed_fingerprint.as_deref(),
        Some("blocked"),
        "dấu vân tay của lần đẩy trước còn đó để so"
    );
}

/// máy chấm công mới nhận TOÀN BỘ người hiện có (chưa có dấu vân tay); máy cũ không có việc
#[test]
fn a_new_terminal_gets_every_existing_person() {
    let store = store_with_terminals(false);
    apply(
        &store,
        vec![party(1, 3), party(2, 1), card(10, 1, "C1", 2)],
        "c1",
    );
    sync_everything(&store, "fp");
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
    assert_eq!(pending_parties(&store, "T2"), vec![1, 2]);
    assert!(rows.iter().all(|r| r.pushed_fingerprint.is_none()));
}

// ---- trạng thái đồng bộ -------------------------------------------------------------------------

/// đẩy xong thì `synced` và ghi dấu vân tay; người đổi tiếp thì quay về `pending`, dấu vân tay đã đẩy vẫn còn để so
#[test]
fn mark_synced_records_the_fingerprint_and_a_later_change_puts_the_row_back_to_pending() {
    let store = store_with_terminals(false);
    apply(&store, vec![party(7, 1)], "c1");
    let row = pending(&store).remove(0);

    store
        .mark_synced(&row.key, "fp1", row.generation, NOW)
        .expect("không lỗi");
    assert_eq!(sync_state(&store, &person_key("T1", 7)), "synced");
    assert!(pending(&store).is_empty());

    apply(&store, vec![party(7, 2)], "c2");

    let rows = pending(&store);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].pushed_fingerprint.as_deref(), Some("fp1"));
    assert!(rows[0].generation > row.generation);
}

/// đẩy xong một thế hệ cũ trong lúc người đã đổi tiếp thì chưa được coi là `synced`, nhưng dấu vân tay vừa đẩy vẫn được ghi (máy đang có thật thứ đó)
#[test]
fn pushing_an_older_generation_keeps_the_row_pending() {
    let store = store_with_terminals(false);
    apply(&store, vec![party(7, 1)], "c1");
    let row = pending(&store).remove(0);
    apply(&store, vec![card(70, 7, "C", 1)], "c2");

    store
        .mark_synced(&row.key, "fp-old", row.generation, NOW)
        .expect("không lỗi");

    assert_eq!(sync_state(&store, &person_key("T1", 7)), "pending");
    assert_eq!(
        pending(&store)[0].pushed_fingerprint.as_deref(),
        Some("fp-old")
    );
}

/// bỏ dấu vân tay đã đẩy (trước khi gửi lệnh đầu của một lần đẩy): dòng giữ nguyên trạng thái, chỉ mất dấu vân tay; dòng lạ thì `NotFound`
#[test]
fn forgetting_the_pushed_fingerprint_keeps_the_state() {
    let store = store_with_terminals(false);
    apply(&store, vec![party(7, 1)], "c1");
    sync_everything(&store, "fp");
    let k = person_key("T1", 7);

    store.forget_pushed(&k).expect("không lỗi");
    let missing = store
        .forget_pushed(&person_key("T9", 9))
        .expect_err("không có dòng");

    assert_eq!(sync_state(&store, &k), "synced");
    let fingerprint: Option<String> = store
        .with_connection(|c| {
            c.query_row(
                "SELECT pushed_fingerprint FROM terminal_sync WHERE terminal_id = 'T1' AND ref_id = 7",
                [],
                |r| r.get(0),
            )
        })
        .expect("đọc");
    assert_eq!(fingerprint, None);
    assert_eq!(missing.kind(), ErrorKind::NotFound);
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
        .mark_synced(&k, "fp", due[0].generation, TimeMs(50_100))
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
    sync_everything(&store, "fp");

    let conflict = store
        .mark_sync_failed(&k, "x", SyncFailure::RetryAt(TimeMs(1)), NOW)
        .expect_err("synced -> failed bị cấm");
    let missing = store
        .mark_synced(&person_key("T9", 9), "fp", 1, NOW)
        .expect_err("không có dòng");

    assert_eq!(conflict.kind(), ErrorKind::Conflict);
    assert_eq!(missing.kind(), ErrorKind::NotFound);
    assert_eq!(
        sync_state(&store, &k),
        "synced",
        "giao dịch hỏng được hoàn tác"
    );
}

// ---- ảnh mặt ------------------------------------------------------------------------------------

/// ảnh mặt: chưa có thì `None` (không phải lỗi); có URL thì trả URL; có dữ liệu thì giữ nguyên từng byte
#[test]
fn face_source_is_none_until_the_image_arrives_and_keeps_urls_and_bytes() {
    let store = store_with_terminals(false);
    apply(
        &store,
        vec![
            party(7, 1),
            face_credential(71, 7, CredentialStatus::Active, 1),
            party(8, 1),
            face_credential(72, 8, CredentialStatus::Active, 1),
        ],
        "c1",
    );
    assert_eq!(
        store.face_source(CredentialId(71)).expect("không lỗi"),
        None,
        "chưa có ảnh"
    );

    apply(
        &store,
        vec![
            face_image(71, "http://server/face/p7.jpg", 1),
            Change::Face(FaceRecord {
                credential_id: CredentialId(72),
                source: FaceSource::Bytes(vec![0xFF, 0xD8, 0x00, 0x01]),
                version: 1,
            }),
        ],
        "c2",
    );

    assert_eq!(
        store.face_source(CredentialId(71)).expect("không lỗi"),
        Some(FaceSource::Url("http://server/face/p7.jpg".to_string()))
    );
    assert_eq!(
        store.face_source(CredentialId(72)).expect("không lỗi"),
        Some(FaceSource::Bytes(vec![0xFF, 0xD8, 0x00, 0x01]))
    );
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
    sync_everything(&store, "fp"); // giả lập đã đẩy xong xuống máy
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

    assert_eq!(pending_parties(&store, "T1"), vec![1]);
    let state = state_of(&store, 1);
    assert_eq!(state.status, PartyStatus::Inactive);
    assert!(state.cards.is_empty(), "thẻ đã thu hồi");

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

/// thẻ bị xóa trên server: thẻ thu hồi và người sở hữu phải được đẩy lại
#[test]
fn a_card_deleted_on_the_server_requeues_its_owner() {
    let store = store_with_terminals(false);
    apply(&store, vec![party(1, 1), card(10, 1, "C1", 1)], "c1");
    sync_everything(&store, "fp");

    apply(
        &store,
        vec![Change::Gone {
            kind: GoneKind::Credential,
            cloud_id: "cc10".to_string(),
            version: 1,
        }],
        "c2",
    );

    assert_eq!(pending_parties(&store, "T1"), vec![1]);
    assert!(state_of(&store, 1).cards.is_empty());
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

/// yêu cầu đẩy lại (`resync_seq` tăng): mọi người của RIÊNG máy đó về `pending` và mất dấu vân tay, người thiếu dòng được thêm lại
#[test]
fn a_higher_resync_number_requeues_only_that_terminal_and_restores_missing_rows() {
    let store = store_with_terminals(true);
    apply(&store, vec![party(7, 1), party(8, 1)], "c1");
    sync_everything(&store, "fp");
    store
        .with_connection(|c| {
            c.execute(
                "DELETE FROM terminal_sync WHERE terminal_id = 'T1' AND ref_id = 8",
                [],
            )
        })
        .expect("làm mất một dòng");
    let Change::Terminal(mut record) = terminal("T1", 1, "192.168.1.1", 2) else {
        panic!("cần bản ghi máy")
    };
    record.resync_seq = 1;

    apply(&store, vec![Change::Terminal(record)], "c2");

    assert_eq!(pending_parties(&store, "T1"), vec![7, 8]);
    assert!(
        pending(&store)
            .iter()
            .all(|row| row.pushed_fingerprint.is_none())
    );
    assert_eq!(sync_state(&store, &person_key("T2", 7)), "synced");
    let stored = store.station_config().expect("đọc cấu hình");
    assert_eq!(stored[0].terminal.as_ref().map(|t| t.resync_seq), Some(1));
}
