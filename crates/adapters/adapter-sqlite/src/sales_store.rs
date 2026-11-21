//! Cài `SalesStore` bằng SQLite: phiên đổ (`fuel_session`), giao dịch (`sale`) và dòng `outbox`.
//!
//! **Nguyên tử:** lưu giao dịch, chuyển phiên sang `completed` và ghi outbox `sale.completed` nằm trong MỘT giao dịch SQLite: hoặc có cả
//! ba, hoặc không có gì. Đổi sang trạng thái cuối không bơm (`timed_out`, `enable_failed`, `cancelled`) cũng ghi outbox `session.closed` cùng lúc.
//!
//! **Luật do DB giữ:** trigger `trg_session_guard` chặn bước chuyển trạng thái sai (báo `Conflict`); `UNIQUE (pump_id, seq)` chống
//! ghi trùng cùng một lần bơm; `UNIQUE (session_id)` đảm bảo mỗi phiên tối đa một giao dịch.
//!
//! Phiên phải ở `pumping` thì mới `save_sale` được (trigger chỉ cho `pumping -> completed`): `edge-service` phải báo `Pumping` trước.

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde_json::json;
use station_core::{PortError, PortResult, SessionId, TimeMs};
use station_ports::sales_store::{NewSale, NewSession, SalesStore, SaveOutcome, SessionState};

use crate::SqliteStore;
use crate::convert::{time_to_db, u64_to_db};

/// Thông tin của phiên dùng cho payload outbox.
struct SessionInfo {
    pump_id: i64,
    pump_name: String,
    driver_id: i64,
    vehicle_id: i64,
    /// Mã (employeeNo) của tài xế và xe: cloud nhận biết theo mã vì Edge không biết id của cloud.
    driver_code: Option<String>,
    vehicle_code: Option<String>,
}

fn load_session(transaction: &Transaction<'_>, id: i64) -> rusqlite::Result<Option<SessionInfo>> {
    transaction
        .query_row(
            "SELECT pump_id, pump_name, driver_id, vehicle_id,
                    (SELECT code FROM party WHERE party.id = fuel_session.driver_id),
                    (SELECT code FROM party WHERE party.id = fuel_session.vehicle_id)
             FROM fuel_session WHERE id = ?1",
            params![id],
            |row| {
                Ok(SessionInfo {
                    pump_id: row.get(0)?,
                    pump_name: row.get(1)?,
                    driver_id: row.get(2)?,
                    vehicle_id: row.get(3)?,
                    driver_code: row.get(4)?,
                    vehicle_code: row.get(5)?,
                })
            },
        )
        .optional()
}

/// Thêm một dòng outbox. Cùng `idempotency_key` thì bỏ qua (làm lại không hại). `next_attempt_at = created_at`: đến hạn ngay.
fn insert_outbox(
    transaction: &Transaction<'_>,
    key: &str,
    topic: &str,
    payload: &str,
    created_at: i64,
) -> rusqlite::Result<()> {
    transaction.execute(
        "INSERT INTO outbox (idempotency_key, topic, payload, created_at, next_attempt_at)
         VALUES (?1, ?2, ?3, ?4, ?4)
         ON CONFLICT (idempotency_key) DO NOTHING",
        params![key, topic, payload, created_at],
    )?;
    Ok(())
}

const fn state_text(state: SessionState) -> &'static str {
    match state {
        SessionState::Paired => "paired",
        SessionState::Unlocking => "unlocking",
        SessionState::Ready => "ready",
        SessionState::Pumping => "pumping",
        SessionState::Completed => "completed",
        SessionState::EnableFailed => "enable_failed",
        SessionState::TimedOut => "timed_out",
        SessionState::Aborted => "aborted",
        SessionState::Cancelled => "cancelled",
    }
}

/// Trạng thái cuối: sau đó phiên không đổi được nữa.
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

/// Trạng thái cuối mà phiên đóng lại **không có bơm**: cần báo cho cloud bằng `session.closed`.
const fn closes_without_sale(state: SessionState) -> bool {
    match state {
        SessionState::TimedOut | SessionState::EnableFailed | SessionState::Cancelled => true,
        SessionState::Paired
        | SessionState::Unlocking
        | SessionState::Ready
        | SessionState::Pumping
        | SessionState::Completed
        | SessionState::Aborted => false,
    }
}

/// Kết quả bên trong giao dịch, để phân biệt các tình huống không phải lỗi SQL.
enum Inside<T> {
    Done(T),
    NoSession,
}

impl SalesStore for SqliteStore {
    fn open_session(&self, session: &NewSession) -> PortResult<SessionId> {
        let paired_at = time_to_db(session.paired_at)?;
        self.with_connection(|connection: &Connection| {
            connection.execute(
                "INSERT INTO fuel_session
                    (driver_id, vehicle_id, driver_cred_id, vehicle_cred_id, pump_id, pump_name, paired_at, state_changed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                params![
                    session.driver.0,
                    session.vehicle.0,
                    session.driver_credential.0,
                    session.vehicle_credential.0,
                    session.pump.0,
                    session.pump_name,
                    paired_at,
                ],
            )?;
            Ok(SessionId(connection.last_insert_rowid()))
        })
    }

    fn set_session_state(
        &self,
        session: SessionId,
        to: SessionState,
        at: TimeMs,
    ) -> PortResult<()> {
        let at = time_to_db(at)?;
        let outcome = self.with_connection(|connection| {
            let transaction = connection.unchecked_transaction()?;
            let Some(info) = load_session(&transaction, session.0)? else {
                return Ok(Inside::NoSession);
            };
            transaction.execute(
                "UPDATE fuel_session
                 SET state = ?2,
                     state_changed_at = ?3,
                     unlocked_at = CASE WHEN ?2 = 'ready' THEN ?3 ELSE unlocked_at END,
                     closed_at = CASE WHEN ?4 THEN ?3 ELSE closed_at END
                 WHERE id = ?1",
                params![session.0, state_text(to), at, is_final(to)],
            )?;
            if closes_without_sale(to) {
                let payload = json!({
                    "session_id": session.0,
                    "state": state_text(to),
                    "closed_at_ms": at,
                    "pump_id": info.pump_id,
                    "pump_name": info.pump_name,
                    "driver_id": info.driver_id,
                    "vehicle_id": info.vehicle_id,
                    "driver_code": info.driver_code,
                    "vehicle_code": info.vehicle_code,
                });
                insert_outbox(
                    &transaction,
                    &format!("session:{}:closed", session.0),
                    "session.closed",
                    &payload.to_string(),
                    at,
                )?;
            }
            transaction.commit()?;
            Ok(Inside::Done(()))
        })?;
        match outcome {
            Inside::Done(()) => Ok(()),
            Inside::NoSession => Err(no_session(session)),
        }
    }

    fn save_sale(&self, sale: &NewSale) -> PortResult<SaveOutcome> {
        // Giờ đóng phiên lấy từ giao dịch: adapter không đọc đồng hồ.
        let closed_at = sale.finished_at.or(sale.started_at).ok_or_else(|| {
            PortError::invalid_data(
                "giao dịch thiếu cả finished_at lẫn started_at: không có giờ đóng phiên",
            )
        })?;
        let closed_ms = time_to_db(closed_at)?;
        let sensor_serial = i64::from(sale.sensor_serial.0);
        let seq = i64::from(sale.sale_seq);
        let pumped_ml = u64_to_db(sale.pumped.0, "lượng bơm")?;
        let cost_raw = optional_u64(sale.cost_raw, "số tiền")?;
        let price_raw = optional_u64(sale.price_raw, "đơn giá")?;
        let total_ml = optional_u64(sale.total_ml, "tổng lượng")?;
        let total_cash_raw = optional_u64(sale.total_cash_raw, "tổng tiền")?;
        let started_at = sale.started_at.map(time_to_db).transpose()?;
        let finished_at = sale.finished_at.map(time_to_db).transpose()?;

        let outcome = self.with_connection(|connection| {
            let transaction = connection.unchecked_transaction()?;
            let Some(info) = load_session(&transaction, sale.session.0)? else {
                return Ok(Inside::NoSession);
            };
            let inserted = transaction.execute(
                "INSERT INTO sale (session_id, pump_id, sensor_serial, seq, pumped_ml, cost_raw, price_raw, total_ml,
                                   total_cash_raw, raw_hex, started_at, finished_at, driver_name, vehicle_name, plate)
                 VALUES (?1, ?15, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
                 ON CONFLICT (pump_id, seq) DO NOTHING",
                params![
                    sale.session.0,
                    sensor_serial,
                    seq,
                    pumped_ml,
                    cost_raw,
                    price_raw,
                    total_ml,
                    total_cash_raw,
                    sale.raw_hex,
                    started_at,
                    finished_at,
                    sale.driver_name,
                    sale.vehicle_name,
                    sale.plate,
                    info.pump_id,
                ],
            )?;
            if inserted == 0 {
                // Cùng (trụ, số thứ tự) đã lưu rồi: không đụng gì thêm, không ghi outbox lần hai.
                return Ok(Inside::Done(SaveOutcome::Duplicate));
            }
            transaction.execute(
                "UPDATE fuel_session SET state = 'completed', state_changed_at = ?2, closed_at = ?2 WHERE id = ?1",
                params![sale.session.0, closed_ms],
            )?;
            let payload = json!({
                "session_id": sale.session.0,
                "pump_id": info.pump_id,
                "pump_name": info.pump_name,
                "driver_id": info.driver_id,
                "vehicle_id": info.vehicle_id,
                "driver_code": info.driver_code,
                "vehicle_code": info.vehicle_code,
                "driver_name": sale.driver_name,
                "vehicle_name": sale.vehicle_name,
                "plate": sale.plate,
                "sensor_serial": sensor_serial,
                "sale_seq": seq,
                "pumped_ml": pumped_ml,
                "cost_raw": cost_raw,
                "price_raw": price_raw,
                "total_ml": total_ml,
                "total_cash_raw": total_cash_raw,
                "started_at_ms": started_at,
                "finished_at_ms": finished_at,
            });
            insert_outbox(
                &transaction,
                &format!("sale:{}:{seq}", info.pump_id),
                "sale.completed",
                &payload.to_string(),
                closed_ms,
            )?;
            transaction.commit()?;
            Ok(Inside::Done(SaveOutcome::Saved))
        })?;
        match outcome {
            Inside::Done(result) => Ok(result),
            Inside::NoSession => Err(no_session(sale.session)),
        }
    }
}

fn optional_u64(value: Option<u64>, what: &str) -> PortResult<Option<i64>> {
    value.map(|v| u64_to_db(v, what)).transpose()
}

fn no_session(session: SessionId) -> PortError {
    PortError::not_found(format!("không có phiên {}", session.0))
}
