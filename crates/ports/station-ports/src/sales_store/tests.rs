//! Unit test của port `SalesStore`: bản giả giữ phiên và giao dịch trong bộ nhớ, giữ các luật mà adapter thật phải giữ.

use std::collections::HashMap;
use std::sync::Mutex;

use station_core::{ErrorKind, PortError};

use super::*;

#[derive(Default)]
struct Inner {
    sessions: HashMap<SessionId, SessionState>,
    sales: Vec<NewSale>,
    outbox_topics: Vec<&'static str>,
    next_id: i64,
}

/// Kho giả: kiểm bước chuyển trạng thái, loại trùng giao dịch, và ghi outbox cùng lúc.
#[derive(Default)]
struct InMemoryStore {
    inner: Mutex<Inner>,
}

/// Trạng thái cuối: không đi tiếp được.
const fn is_final(state: SessionState) -> bool {
    match state {
        SessionState::Completed
        | SessionState::EnableFailed
        | SessionState::TimedOut
        | SessionState::Aborted
        | SessionState::Cancelled => true,
        SessionState::Paired
        | SessionState::Unlocking
        | SessionState::Ready
        | SessionState::Pumping => false,
    }
}

impl SalesStore for InMemoryStore {
    fn open_session(&self, _session: &NewSession) -> PortResult<SessionId> {
        let mut inner = self.inner.lock().unwrap();
        inner.next_id += 1;
        let id = SessionId(inner.next_id);
        inner.sessions.insert(id, SessionState::Paired);
        Ok(id)
    }

    fn set_session_state(
        &self,
        session: SessionId,
        to: SessionState,
        _at: TimeMs,
    ) -> PortResult<()> {
        let mut inner = self.inner.lock().unwrap();
        let current = *inner
            .sessions
            .get(&session)
            .ok_or_else(|| PortError::not_found("không có phiên"))?;
        if is_final(current) {
            return Err(PortError::conflict("phiên đã ở trạng thái cuối"));
        }
        inner.sessions.insert(session, to);
        match to {
            SessionState::TimedOut | SessionState::EnableFailed | SessionState::Cancelled => {
                inner.outbox_topics.push("session.closed");
            }
            SessionState::Paired
            | SessionState::Unlocking
            | SessionState::Ready
            | SessionState::Pumping
            | SessionState::Completed
            | SessionState::Aborted => {}
        }
        Ok(())
    }

    fn save_sale(&self, sale: &NewSale) -> PortResult<SaveOutcome> {
        let mut inner = self.inner.lock().unwrap();
        let duplicate = inner
            .sales
            .iter()
            .any(|old| old.sensor_serial == sale.sensor_serial && old.sale_seq == sale.sale_seq);
        if duplicate {
            return Ok(SaveOutcome::Duplicate);
        }
        // Một giao dịch: sale + phiên Completed + outbox.
        inner.sales.push(sale.clone());
        inner.sessions.insert(sale.session, SessionState::Completed);
        inner.outbox_topics.push("sale.completed");
        Ok(SaveOutcome::Saved)
    }
}

fn new_session() -> NewSession {
    NewSession {
        driver: PartyId(1),
        vehicle: PartyId(2),
        driver_credential: CredentialId(10),
        vehicle_credential: CredentialId(20),
        pump: PumpId(1),
        pump_name: "Trụ 1".to_string(),
        paired_at: TimeMs(1_000),
    }
}

fn sale_for(session: SessionId, seq: u32) -> NewSale {
    NewSale {
        session,
        sensor_serial: SensorSerial(1234),
        sale_seq: seq,
        pumped: Ml(25_825),
        cost_raw: Some(605_751),
        price_raw: Some(23_456),
        total_ml: Some(213_527),
        total_cash_raw: Some(5_008_535),
        raw_hex: None,
        started_at: None,
        finished_at: None,
        driver_name: "Tuấn".to_string(),
        vehicle_name: "Xe 1".to_string(),
        plate: Some("51A-123.45".to_string()),
    }
}

/// lưu giao dịch: một lần ghi cho cả sale, trạng thái phiên và outbox
#[test]
fn saving_a_sale_completes_the_session_and_writes_the_outbox_together() {
    let store = InMemoryStore::default();
    let port: &dyn SalesStore = &store;
    let session = port.open_session(&new_session()).expect("không lỗi");

    let outcome = port.save_sale(&sale_for(session, 49)).expect("không lỗi");

    let inner = store.inner.lock().unwrap();
    assert_eq!(outcome, SaveOutcome::Saved);
    assert_eq!(inner.sessions[&session], SessionState::Completed);
    assert_eq!(inner.outbox_topics, vec!["sale.completed"]);
}

/// ghi lại cùng một lần bơm (cùng serial và số thứ tự) không lưu thêm và không phải lỗi
#[test]
fn saving_the_same_pump_cycle_twice_is_a_duplicate_not_an_error() {
    let store = InMemoryStore::default();
    let session = store.open_session(&new_session()).expect("không lỗi");
    store.save_sale(&sale_for(session, 49)).expect("không lỗi");

    let again = store.save_sale(&sale_for(session, 49)).expect("không lỗi");

    assert_eq!(again, SaveOutcome::Duplicate);
    assert_eq!(store.inner.lock().unwrap().sales.len(), 1);
    assert_eq!(
        store.inner.lock().unwrap().outbox_topics.len(),
        1,
        "không ghi outbox lần hai"
    );
}

/// trạng thái cuối không đổi được nữa (`Conflict`), phiên lạ thì `NotFound`
#[test]
fn final_session_state_cannot_change_and_unknown_session_is_not_found() {
    let store = InMemoryStore::default();
    let session = store.open_session(&new_session()).expect("không lỗi");
    store
        .set_session_state(session, SessionState::Cancelled, TimeMs(2_000))
        .expect("không lỗi");

    let conflict = store
        .set_session_state(session, SessionState::Ready, TimeMs(3_000))
        .expect_err("đã ở trạng thái cuối");
    let missing = store
        .set_session_state(SessionId(999), SessionState::Ready, TimeMs(3_000))
        .expect_err("không có phiên");

    assert_eq!(conflict.kind(), ErrorKind::Conflict);
    assert_eq!(missing.kind(), ErrorKind::NotFound);
}

/// phiên kết thúc không bơm thì ghi outbox `session.closed`
#[test]
fn closing_a_session_without_pumping_writes_a_session_closed_outbox_row() {
    let store = InMemoryStore::default();
    let session = store.open_session(&new_session()).expect("không lỗi");

    store
        .set_session_state(session, SessionState::TimedOut, TimeMs(70_000))
        .expect("không lỗi");

    assert_eq!(
        store.inner.lock().unwrap().outbox_topics,
        vec!["session.closed"]
    );
}
