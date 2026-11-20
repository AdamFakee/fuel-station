//! Cài `OutboxQueue` bằng SQLite: đọc và đánh dấu các dòng của bảng `outbox`.
//!
//! Dòng outbox do `SalesStore` ghi (cùng giao dịch với dữ liệu nghiệp vụ); module này chỉ lo phần của relay.
//!
//! Luật do DB giữ (trigger): dòng `sent` là trạng thái cuối, và `topic`, `payload`, `idempotency_key` không sửa được.
//! Luật do adapter giữ: chỉ dòng `pending` đã đến hạn mới được lấy, theo `id` tăng dần; dòng bị lùi lịch không chặn dòng sau.

use rusqlite::{Connection, params};
use station_core::{PortError, PortResult, TimeMs};
use station_ports::outbox_queue::{Failure, OutboxId, OutboxQueue, OutboxRow};

use crate::SqliteStore;
use crate::convert::{time_from_db, time_to_db, u64_to_db};

impl OutboxQueue for SqliteStore {
    fn due(&self, now: TimeMs, limit: usize) -> PortResult<Vec<OutboxRow>> {
        let now = time_to_db(now)?;
        let limit = u64_to_db(u64::try_from(limit).unwrap_or(u64::MAX), "giới hạn số dòng")?;
        let raw_rows = self.with_connection(|connection| {
            let mut statement = connection.prepare_cached(
                "SELECT id, idempotency_key, topic, payload, created_at, attempts
                 FROM outbox
                 WHERE status = 'pending' AND next_attempt_at <= ?1
                 ORDER BY id
                 LIMIT ?2",
            )?;
            let rows = statement.query_map(params![now, limit], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                ))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?;

        raw_rows
            .into_iter()
            .map(
                |(id, idempotency_key, topic, payload, created_at, attempts)| {
                    Ok(OutboxRow {
                        id: OutboxId(id),
                        idempotency_key,
                        topic,
                        payload,
                        created_at: time_from_db(created_at)?,
                        attempts: u32::try_from(attempts).map_err(|_| {
                            PortError::invalid_data(format!("số lần thử không hợp lệ: {attempts}"))
                        })?,
                    })
                },
            )
            .collect()
    }

    fn mark_sent(&self, id: OutboxId, at: TimeMs) -> PortResult<()> {
        let at = time_to_db(at)?;
        let changed = self.with_connection(|connection| {
            connection.execute(
                "UPDATE outbox SET status = 'sent', sent_at = ?2 WHERE id = ?1",
                params![id.0, at],
            )
        })?;
        if changed == 0 {
            return Err(not_found(id));
        }
        Ok(())
    }

    fn mark_failed(
        &self,
        id: OutboxId,
        error: &str,
        failure: Failure,
        _at: TimeMs,
    ) -> PortResult<()> {
        // Một câu UPDATE: tăng số lần thử, lưu lỗi, rồi hẹn lại hoặc bỏ cuộc. Dòng đã `sent` thì không đụng tới.
        let changed = match failure {
            Failure::RetryAt(retry_at) => {
                let retry_at = time_to_db(retry_at)?;
                self.with_connection(|connection| {
                    connection.execute(
                        "UPDATE outbox
                         SET attempts = attempts + 1, last_error = ?2, next_attempt_at = ?3
                         WHERE id = ?1 AND status <> 'sent'",
                        params![id.0, error, retry_at],
                    )
                })?
            }
            Failure::GiveUp => self.with_connection(|connection| {
                connection.execute(
                    "UPDATE outbox
                     SET attempts = attempts + 1, last_error = ?2, status = 'dead'
                     WHERE id = ?1 AND status <> 'sent'",
                    params![id.0, error],
                )
            })?,
        };
        if changed == 0 {
            return Err(self.why_not_updated(id, "dòng đã gửi rồi")?);
        }
        Ok(())
    }

    fn requeue_dead(&self, id: OutboxId, at: TimeMs) -> PortResult<()> {
        let at = time_to_db(at)?;
        let changed = self.with_connection(|connection| {
            connection.execute(
                "UPDATE outbox SET status = 'pending', next_attempt_at = ?2
                 WHERE id = ?1 AND status = 'dead'",
                params![id.0, at],
            )
        })?;
        if changed == 0 {
            return Err(self.why_not_updated(id, "dòng không ở trạng thái dead")?);
        }
        Ok(())
    }
}

impl SqliteStore {
    /// Một câu UPDATE không đổi dòng nào: do không có dòng (`NotFound`) hay do trạng thái không cho phép (`Conflict`)?
    fn why_not_updated(&self, id: OutboxId, conflict_message: &str) -> PortResult<PortError> {
        let exists = self.with_connection(|connection| row_exists(connection, id))?;
        Ok(if exists {
            PortError::conflict(conflict_message)
        } else {
            not_found(id)
        })
    }
}

fn row_exists(connection: &Connection, id: OutboxId) -> rusqlite::Result<bool> {
    connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM outbox WHERE id = ?1)",
        params![id.0],
        |row| row.get(0),
    )
}

fn not_found(id: OutboxId) -> PortError {
    PortError::not_found(format!("không có dòng outbox {}", id.0))
}
