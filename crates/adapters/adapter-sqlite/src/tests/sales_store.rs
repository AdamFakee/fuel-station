//! Test của `SalesStore` trên SQLite: phiên đổ, giao dịch bơm và dòng outbox đi kèm.

use station_core::{ErrorKind, Ml, PartyId, PumpId, SensorSerial, SessionId, TimeMs};
use station_ports::sales_store::{NewSale, NewSession, SalesStore, SaveOutcome, SessionState};

use super::{SqliteStore, add_credential, add_party, count_rows};
use station_core::CredentialId;

/// Cửa hàng có sẵn tài xế 1 (thẻ 10) và xe 2 (thẻ 20).
fn store_with_people() -> SqliteStore {
    let store = SqliteStore::open_in_memory().expect("mở DB");
    add_party(&store, 1, "driver", "active", ("NULL", "NULL"));
    add_party(&store, 2, "vehicle", "active", ("NULL", "NULL"));
    add_credential(&store, 10, 1, "driver", "card", "D001", "active");
    add_credential(&store, 20, 2, "vehicle", "card", "V001", "active");
    store
}

fn new_session() -> NewSession {
    NewSession {
        driver: PartyId(1),
        vehicle: PartyId(2),
        driver_credential: CredentialId(10),
        vehicle_credential: CredentialId(20),
        pump: PumpId(3),
        pump_name: "Trụ 3".to_string(),
        paired_at: TimeMs(1_000),
    }
}

fn open(store: &SqliteStore) -> SessionId {
    store.open_session(&new_session()).expect("mở phiên")
}

fn sale(session: SessionId, seq: u32) -> NewSale {
    NewSale {
        session,
        sensor_serial: SensorSerial(1234),
        sale_seq: seq,
        pumped: Ml(25_825),
        cost_raw: Some(605_751),
        price_raw: Some(23_456),
        total_ml: Some(213_527),
        total_cash_raw: Some(5_008_535),
        raw_hex: Some("7E 27 06".to_string()),
        started_at: Some(TimeMs(10_000)),
        finished_at: Some(TimeMs(40_000)),
        driver_name: "Tuấn".to_string(),
        vehicle_name: "Xe 1".to_string(),
        plate: Some("51A-123.45".to_string()),
    }
}

/// Đưa phiên tới `Pumping` đi đúng đường.
fn advance_to_pumping(store: &SqliteStore, session: SessionId) {
    for (state, at) in [
        (SessionState::Unlocking, 2_000),
        (SessionState::Ready, 3_000),
        (SessionState::Pumping, 4_000),
    ] {
        store
            .set_session_state(session, state, TimeMs(at))
            .expect("chuyển trạng thái hợp lệ");
    }
}

fn session_row(
    store: &SqliteStore,
    session: SessionId,
) -> (String, Option<i64>, Option<i64>, i64, String) {
    store
        .with_connection(|c| {
            c.query_row(
                "SELECT state, unlocked_at, closed_at, pump_id, pump_name FROM fuel_session WHERE id = ?1",
                [session.0],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
        })
        .expect("đọc phiên")
}

fn outbox_topics(store: &SqliteStore) -> Vec<String> {
    store
        .with_connection(|c| {
            let mut statement = c.prepare("SELECT topic FROM outbox ORDER BY id")?;
            statement.query_map([], |r| r.get(0))?.collect()
        })
        .expect("đọc outbox")
}

/// phiên ghi lại trụ nào (mã và tên lúc đó)
#[test]
fn session_records_which_pump_and_keeps_name_snapshot() {
    let store = store_with_people();

    let session = open(&store);

    let (state, _, _, pump_id, pump_name) = session_row(&store, session);
    assert_eq!(
        (state.as_str(), pump_id, pump_name.as_str()),
        ("paired", 3, "Trụ 3")
    );
}

/// trigger chặn bước nhảy sai; trạng thái cuối không đổi được nữa
#[test]
fn session_state_rejects_invalid_transition() {
    let store = store_with_people();
    let session = open(&store);

    let skip_ahead = store
        .set_session_state(session, SessionState::Pumping, TimeMs(2_000))
        .expect_err("paired -> pumping bị cấm");
    store
        .set_session_state(session, SessionState::Cancelled, TimeMs(3_000))
        .expect("paired -> cancelled hợp lệ");
    let after_final = store
        .set_session_state(session, SessionState::Ready, TimeMs(4_000))
        .expect_err("trạng thái cuối");

    assert_eq!(skip_ahead.kind(), ErrorKind::Conflict);
    assert_eq!(after_final.kind(), ErrorKind::Conflict);
    assert_eq!(
        session_row(&store, session).0,
        "cancelled",
        "bước bị từ chối không đổi gì"
    );
}

/// phiên lạ thì `NotFound`
#[test]
fn unknown_session_is_not_found() {
    let store = store_with_people();

    let error = store
        .set_session_state(SessionId(999), SessionState::Cancelled, TimeMs(1))
        .expect_err("không có phiên");

    assert_eq!(error.kind(), ErrorKind::NotFound);
}

/// giờ mở khóa và giờ đóng phiên được ghi; mỗi lần đổi trạng thái để lại một dòng lịch sử (trigger)
#[test]
fn session_state_changes_record_timestamps_and_history() {
    let store = store_with_people();
    let session = open(&store);

    advance_to_pumping(&store, session);
    store.save_sale(&sale(session, 1)).expect("lưu giao dịch");

    let (state, unlocked_at, closed_at, _, _) = session_row(&store, session);
    assert_eq!(state, "completed");
    assert_eq!(unlocked_at, Some(3_000), "giờ vào trạng thái ready");
    assert_eq!(closed_at, Some(40_000), "giờ kết thúc bơm");
    // paired (lúc tạo) + unlocking + ready + pumping + completed
    assert_eq!(count_rows(&store, "session_event"), 5);
}

/// lưu giao dịch: sale, trạng thái phiên và outbox cùng được ghi
#[test]
fn saving_a_sale_writes_sale_completes_session_and_queues_the_outbox() {
    let store = store_with_people();
    let session = open(&store);
    advance_to_pumping(&store, session);

    let outcome = store.save_sale(&sale(session, 49)).expect("không lỗi");

    assert_eq!(outcome, SaveOutcome::Saved);
    assert_eq!(count_rows(&store, "sale"), 1);
    assert_eq!(session_row(&store, session).0, "completed");
    assert_eq!(outbox_topics(&store), vec!["sale.completed"]);
    let key: String = store
        .with_connection(|c| c.query_row("SELECT idempotency_key FROM outbox", [], |r| r.get(0)))
        .expect("đọc khóa");
    assert_eq!(key, "sale:3:49"); // sale:<trụ>:<số thứ tự>
}

/// lỗi giữa chừng thì cả hai cùng hoàn tác: phiên chưa ở `pumping` thì trigger chặn bước `completed`, sale và outbox không được ghi
#[test]
fn sale_and_outbox_are_written_atomically() {
    let store = store_with_people();
    let session = open(&store); // vẫn ở `paired`, chưa `pumping`

    let error = store
        .save_sale(&sale(session, 49))
        .expect_err("không được hoàn tất từ paired");

    assert_eq!(error.kind(), ErrorKind::Conflict);
    assert_eq!(
        count_rows(&store, "sale"),
        0,
        "sale đã chèn phải được hoàn tác"
    );
    assert_eq!(count_rows(&store, "outbox"), 0);
    assert_eq!(session_row(&store, session).0, "paired");
}

/// ghi lại cùng một lần bơm (cùng serial và số thứ tự) không lưu thêm và không ghi outbox lần hai
#[test]
fn saving_the_same_pump_cycle_twice_is_a_duplicate() {
    let store = store_with_people();
    let session = open(&store);
    advance_to_pumping(&store, session);
    store.save_sale(&sale(session, 49)).expect("không lỗi");

    let again = store.save_sale(&sale(session, 49)).expect("không lỗi");

    assert_eq!(again, SaveOutcome::Duplicate);
    assert_eq!(count_rows(&store, "sale"), 1);
    assert_eq!(count_rows(&store, "outbox"), 1);
}

/// mỗi phiên tối đa một giao dịch
#[test]
fn a_session_can_have_only_one_sale() {
    let store = store_with_people();
    let session = open(&store);
    advance_to_pumping(&store, session);
    store.save_sale(&sale(session, 49)).expect("không lỗi");

    let second = store
        .save_sale(&sale(session, 50))
        .expect_err("phiên đã có giao dịch");

    assert_eq!(second.kind(), ErrorKind::Conflict);
    assert_eq!(count_rows(&store, "sale"), 1);
}

/// giao dịch không có giờ nào thì không có giờ đóng phiên: từ chối, không đoán; phiên lạ thì `NotFound`
#[test]
fn sale_needs_a_timestamp_and_an_existing_session() {
    let store = store_with_people();
    let session = open(&store);
    advance_to_pumping(&store, session);
    let mut no_time = sale(session, 49);
    no_time.started_at = None;
    no_time.finished_at = None;

    let invalid = store.save_sale(&no_time).expect_err("thiếu giờ");
    let missing = store
        .save_sale(&sale(SessionId(999), 1))
        .expect_err("không có phiên");

    assert_eq!(invalid.kind(), ErrorKind::InvalidData);
    assert_eq!(missing.kind(), ErrorKind::NotFound);
}

/// phiên đóng không bơm thì ghi outbox `session.closed`
#[test]
fn closing_a_session_without_pumping_queues_a_session_closed_row() {
    let store = store_with_people();
    let session = open(&store);

    store
        .set_session_state(session, SessionState::Cancelled, TimeMs(9_000))
        .expect("không lỗi");

    assert_eq!(outbox_topics(&store), vec!["session.closed"]);
    let payload: String = store
        .with_connection(|c| c.query_row("SELECT payload FROM outbox", [], |r| r.get(0)))
        .expect("đọc payload");
    assert!(
        payload.contains("\"state\":\"cancelled\""),
        "payload: {payload}"
    );
    assert!(
        payload.contains("\"pump_name\":\"Trụ 3\""),
        "payload: {payload}"
    );
}

/// mở phiên với người không có thì bị khóa ngoại chặn
#[test]
fn opening_a_session_for_unknown_people_is_rejected() {
    let store = SqliteStore::open_in_memory().expect("mở DB");

    let error = store
        .open_session(&new_session())
        .expect_err("không có người");

    assert_eq!(error.kind(), ErrorKind::Conflict);
}
