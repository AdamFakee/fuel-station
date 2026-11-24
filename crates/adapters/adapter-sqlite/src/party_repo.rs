//! Cài `PartyRepo` bằng SQLite: ghi danh mục và cấu hình trạm, cursor, và các dòng đồng bộ xuống máy chấm công (`terminal_sync`).
//!
//! **`apply` là một giao dịch:** ghi danh mục, đặt các dòng `terminal_sync` về `pending` và dời cursor cùng lúc. Lỗi giữa chừng thì không có gì
//! được ghi, cursor không dời (xem [`SqliteStore::apply`]).
//!
//! **Chỉ áp bản mới hơn:** bản ghi có `version` thấp hơn hoặc bằng bản đang có thì bỏ qua (áp lại không hại). `version` từ server phải từ 1 trở lên
//! (0 nghĩa là "chưa từng đẩy" ở `terminal_sync.pushed_version`).
//!
//! **Hành động đồng bộ suy ra từ trạng thái:** người `active` thì `Upsert`, `blocked` hoặc `inactive` thì `Delete` (gỡ khỏi máy); credential `active` thì
//! `Upsert`, `revoked` thì `Delete`. Máy chấm công mới (vừa thêm) nhận dòng đồng bộ cho TOÀN BỘ danh mục hiện có.
//!
//! **Đường chuyển trạng thái của `terminal_sync`** do trigger `trg_terminal_sync_guard` giữ (`pending -> synced | failed`, `failed -> pending | dead`,
//! `dead -> pending`, `synced -> pending`); adapter đi đúng đường đó, ví dụ `failed -> pending -> synced`, và chuyển trái luật thì báo `Conflict`.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use station_core::{
    CredentialId, Method, PartyId, PortError, PortResult, PumpId, Secret, SensorSerial, TerminalId,
    TimeMs,
};
use station_ports::master_data_source::{
    Change, CredentialRecord, Cursor, FaceRecord, FaceSource, GoneKind, PartyRecord, PullBatch,
    PumpRecord, Removed, SensorRecord, TerminalRecord,
};
use station_ports::party_repo::{
    ApplyReport, PartyRepo, PumpSetup, SyncAction, SyncFailure, SyncKey, SyncRecord, SyncRow,
};
use station_ports::terminal_admin::TerminalCommand;

use crate::SqliteStore;
use crate::convert::{
    credential_status_from_text, credential_status_text, method_from_text, method_text,
    millis_to_seconds, party_kind_text, party_status_from_text, party_status_text, time_to_db,
    u32_from_db, u64_from_db, u64_to_db,
};

/// Kết quả áp một thay đổi.
enum ChangeOutcome {
    Applied,
    /// Bản đang có mới hơn hoặc bằng (hoặc thứ cần gỡ đã không còn).
    Skipped,
    /// Credential nhắc tới một người chưa có trong DB.
    MissingParty(PartyId),
}

/// Khóa trong `terminal_sync`: (`kind`, `ref_id`).
const fn key_parts(record: SyncRecord) -> (&'static str, i64) {
    match record {
        SyncRecord::Person(id) => ("party", id.0),
        SyncRecord::Card(id) | SyncRecord::Face(id) => ("credential", id.0),
    }
}

/// `version` của một thay đổi (`None` với thay đổi gỡ bỏ).
const fn change_version(change: &Change) -> Option<u64> {
    match change {
        Change::Party(record) => Some(record.version),
        Change::Credential(record) => Some(record.version),
        Change::Face(record) => Some(record.version),
        Change::Pump(record) => Some(record.version),
        Change::Sensor(record) => Some(record.version),
        Change::Terminal(record) => Some(record.version),
        Change::Removed(_) | Change::Gone { .. } => None,
    }
}

/// `version` đã kiểm tra (từ 1 đến `i64::MAX`) sang cột INTEGER.
fn db_version(version: u64) -> i64 {
    i64::try_from(version).unwrap_or(i64::MAX)
}

fn validate_versions(batch: &PullBatch) -> PortResult<()> {
    for change in &batch.changes {
        if let Some(version) = change_version(change) {
            if version == 0 || i64::try_from(version).is_err() {
                return Err(PortError::invalid_data(format!(
                    "version không hợp lệ (phải từ 1 và vừa số nguyên có dấu): {version}"
                )));
            }
        }
    }
    Ok(())
}

impl PartyRepo for SqliteStore {
    fn cursor(&self) -> PortResult<Option<Cursor>> {
        let cursor = self.with_connection(|connection| {
            connection
                .query_row(
                    "SELECT cursor FROM sync_cursor WHERE source = 'cloud'",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .optional()
        })?;
        Ok(cursor.map(Cursor))
    }

    fn apply(&self, batch: &PullBatch, now: TimeMs) -> PortResult<ApplyReport> {
        validate_versions(batch)?;
        let now_ms = time_to_db(now)?;
        let now_s = millis_to_seconds(now);

        self.with_connection(|connection| {
            let transaction = connection.unchecked_transaction()?;
            let (mut applied, mut skipped_stale) = (0, 0);
            for change in &batch.changes {
                // Mỗi thay đổi trong một savepoint: một bản ghi vi phạm ràng buộc của DB (ví dụ hai máy chấm công cùng
                // địa chỉ) bị bỏ riêng và ghi cảnh báo, không làm hỏng cả lô và chặn đồng bộ mãi mãi.
                transaction.execute_batch("SAVEPOINT apply_change")?;
                let before = describe_before(&transaction, change)?;
                match apply_change(&transaction, change, now_s, now_ms) {
                    Ok(ChangeOutcome::Applied) => {
                        applied += 1;
                        if let Some(before) = before {
                            record_sync_log(change, &before, now_ms);
                        }
                        transaction.execute_batch("RELEASE apply_change")?;
                    }
                    Ok(ChangeOutcome::Skipped) => {
                        skipped_stale += 1;
                        transaction.execute_batch("RELEASE apply_change")?;
                    }
                    // Credential của một người không còn trong danh mục (ví dụ người đã bị xóa trên server): bỏ riêng credential đó.
                    Ok(ChangeOutcome::MissingParty(party)) => {
                        transaction.execute_batch("ROLLBACK TO apply_change; RELEASE apply_change")?;
                        log::warn!(
                            "đồng bộ: bỏ qua credential của người {} vì người đó không còn trong danh mục",
                            party.0
                        );
                    }
                    Err(rusqlite::Error::SqliteFailure(failure, message))
                        if failure.code == rusqlite::ErrorCode::ConstraintViolation =>
                    {
                        transaction.execute_batch("ROLLBACK TO apply_change; RELEASE apply_change")?;
                        log::warn!(
                            "đồng bộ: bỏ qua một thay đổi từ server vì vi phạm ràng buộc của DB ({}): {:?}",
                            message.unwrap_or_default(),
                            change_label(change)
                        );
                    }
                    Err(error) => return Err(error),
                }
            }
            transaction.execute(
                "INSERT INTO sync_cursor (source, cursor, updated_at) VALUES ('cloud', ?1, ?2)
                 ON CONFLICT (source) DO UPDATE SET cursor = excluded.cursor, updated_at = excluded.updated_at",
                params![batch.next_cursor.0, now_ms],
            )?;
            transaction.commit()?;
            Ok(ApplyReport {
                applied,
                skipped_stale,
            })
        })
    }

    fn station_config(&self) -> PortResult<Vec<PumpSetup>> {
        let (pumps, sensors, terminals) = self.with_connection(|connection| {
            Ok((
                load_pumps(connection)?,
                load_sensors(connection)?,
                load_terminals(connection)?,
            ))
        })?;
        let mut sensors: HashMap<i64, SensorRecord> =
            sensors.into_iter().map(|s| (s.pump_id.0, s)).collect();
        let mut terminals: HashMap<i64, TerminalRecord> =
            terminals.into_iter().map(|t| (t.pump_id.0, t)).collect();
        Ok(pumps
            .into_iter()
            .map(|pump| {
                let id = pump.id.0;
                PumpSetup {
                    pump,
                    sensor: sensors.remove(&id),
                    terminal: terminals.remove(&id),
                }
            })
            .collect())
    }

    fn pending_sync(&self, now: TimeMs, limit: usize) -> PortResult<Vec<SyncRow>> {
        let now = time_to_db(now)?;
        let limit = u64_to_db(u64::try_from(limit).unwrap_or(u64::MAX), "giới hạn số dòng")?;
        let raw_rows = self.with_connection(|connection| {
            let mut statement = connection.prepare_cached(
                "SELECT ts.terminal_id, ts.kind, ts.ref_id, ts.desired_version, ts.pushed_version, ts.attempts,
                        p.status, c.status, c.method, cp.status
                 FROM terminal_sync ts
                 LEFT JOIN party p ON ts.kind = 'party' AND p.id = ts.ref_id
                 LEFT JOIN credential c ON ts.kind = 'credential' AND c.id = ts.ref_id
                 LEFT JOIN party cp ON cp.id = c.party_id
                 WHERE ts.state IN ('pending', 'failed') AND ts.next_attempt_at <= ?1
                 ORDER BY ts.terminal_id, ts.kind, ts.ref_id
                 LIMIT ?2",
            )?;
            let rows = statement.query_map(params![now, limit], |row| {
                Ok(RawSync {
                    terminal: row.get(0)?,
                    kind: row.get(1)?,
                    ref_id: row.get(2)?,
                    desired: row.get(3)?,
                    pushed: row.get(4)?,
                    attempts: row.get(5)?,
                    party_status: row.get(6)?,
                    credential_status: row.get(7)?,
                    credential_method: row.get(8)?,
                    credential_party_status: row.get(9)?,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?;

        let mut rows = Vec::with_capacity(raw_rows.len());
        for raw in raw_rows {
            if let Some(row) = into_sync_row(raw)? {
                rows.push(row);
            }
        }
        Ok(rows)
    }

    fn command_for(&self, row: &SyncRow) -> PortResult<Option<TerminalCommand>> {
        match row.key.record {
            SyncRecord::Person(id) => self.person_command(id, row.action),
            SyncRecord::Card(id) => self.card_command(id, row.action),
            SyncRecord::Face(id) => self.face_command(id, row.action),
        }
    }

    fn mark_synced(&self, key: &SyncKey, version: u64, at: TimeMs) -> PortResult<()> {
        let version = u64_to_db(version, "phiên bản đã đẩy")?;
        let at = time_to_db(at)?;
        let (kind, ref_id) = key_parts(key.record);
        let terminal = key.terminal.as_str();
        let changed = self.with_connection(|connection| {
            let transaction = connection.unchecked_transaction()?;
            // `failed -> synced` bị trigger cấm: phải qua `pending`.
            transaction.execute(
                "UPDATE terminal_sync SET state = 'pending'
                 WHERE terminal_id = ?1 AND kind = ?2 AND ref_id = ?3 AND state = 'failed'",
                params![terminal, kind, ref_id],
            )?;
            // Bản ghi đã đổi tiếp trong lúc đẩy (`desired_version` cao hơn bản vừa đẩy) thì vẫn `pending` để đẩy lại.
            let changed = transaction.execute(
                "UPDATE terminal_sync
                 SET pushed_version = ?4,
                     state = CASE WHEN ?4 >= desired_version THEN 'synced' ELSE 'pending' END,
                     attempts = 0, last_error = NULL, updated_at = ?5
                 WHERE terminal_id = ?1 AND kind = ?2 AND ref_id = ?3",
                params![terminal, kind, ref_id, version, at],
            )?;
            transaction.commit()?;
            Ok(changed)
        })?;
        if changed == 0 {
            return Err(sync_not_found(key));
        }
        Ok(())
    }

    fn mark_sync_failed(
        &self,
        key: &SyncKey,
        error: &str,
        failure: SyncFailure,
        at: TimeMs,
    ) -> PortResult<()> {
        let at = time_to_db(at)?;
        let (kind, ref_id) = key_parts(key.record);
        let terminal = key.terminal.as_str();
        let (retry_at, dead) = match failure {
            SyncFailure::RetryAt(retry_at) => (time_to_db(retry_at)?, false),
            SyncFailure::Dead => (at, true),
        };
        let changed = self.with_connection(|connection| {
            let transaction = connection.unchecked_transaction()?;
            // `pending -> dead` bị trigger cấm: phải thử và lỗi (`failed`) trước.
            let changed = transaction.execute(
                "UPDATE terminal_sync
                 SET state = 'failed', attempts = attempts + 1, last_error = ?4, next_attempt_at = ?5, updated_at = ?6
                 WHERE terminal_id = ?1 AND kind = ?2 AND ref_id = ?3",
                params![terminal, kind, ref_id, error, retry_at, at],
            )?;
            if changed > 0 && dead {
                transaction.execute(
                    "UPDATE terminal_sync SET state = 'dead'
                     WHERE terminal_id = ?1 AND kind = ?2 AND ref_id = ?3",
                    params![terminal, kind, ref_id],
                )?;
            }
            transaction.commit()?;
            Ok(changed)
        })?;
        if changed == 0 {
            return Err(sync_not_found(key));
        }
        Ok(())
    }

    fn requeue_dead_sync(&self, at: TimeMs) -> PortResult<usize> {
        let at = time_to_db(at)?;
        self.with_connection(|connection| {
            connection.execute(
                "UPDATE terminal_sync
                 SET state = 'pending', attempts = 0, next_attempt_at = 0, updated_at = ?1
                 WHERE state = 'dead'",
                params![at],
            )
        })
    }
}

// ---- áp thay đổi --------------------------------------------------------------------------------

fn apply_change(
    tx: &Transaction<'_>,
    change: &Change,
    now_s: i64,
    now_ms: i64,
) -> rusqlite::Result<ChangeOutcome> {
    match change {
        Change::Party(record) => apply_party(tx, record, now_s, now_ms),
        Change::Credential(record) => apply_credential(tx, record, now_s, now_ms),
        Change::Face(record) => apply_face(tx, record, now_s, now_ms),
        Change::Pump(record) => apply_pump(tx, record, now_s),
        Change::Sensor(record) => apply_sensor(tx, record, now_s),
        Change::Terminal(record) => apply_terminal(tx, record, now_s, now_ms),
        Change::Removed(removed) => apply_removed(tx, removed),
        Change::Gone { kind, cloud_id, .. } => apply_gone(tx, *kind, cloud_id, now_s, now_ms),
    }
}

/// Bản đang có (nếu có) đã mới hơn hoặc bằng `incoming` chưa.
fn is_stale(
    tx: &Transaction<'_>,
    sql: &str,
    key: impl rusqlite::Params,
    incoming: i64,
) -> rusqlite::Result<bool> {
    let existing: Option<i64> = tx.query_row(sql, key, |row| row.get(0)).optional()?;
    Ok(existing.is_some_and(|version| version >= incoming))
}

fn apply_party(
    tx: &Transaction<'_>,
    record: &PartyRecord,
    now_s: i64,
    now_ms: i64,
) -> rusqlite::Result<ChangeOutcome> {
    let version = db_version(record.version);
    let person = &record.person;
    if is_stale(
        tx,
        "SELECT version FROM party WHERE id = ?1",
        params![person.id.0],
        version,
    )? {
        return Ok(ChangeOutcome::Skipped);
    }
    let old_status: Option<String> = tx
        .query_row(
            "SELECT status FROM party WHERE id = ?1",
            params![person.id.0],
            |row| row.get(0),
        )
        .optional()?;
    tx.execute(
        "INSERT INTO party (id, code, kind, name, plate, status, valid_from, valid_to, allowed_here, created_at, updated_at, cloud_id, version)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?12, ?9, ?9, ?10, ?11)
         ON CONFLICT (id) DO UPDATE SET
             code = excluded.code, kind = excluded.kind, name = excluded.name, plate = excluded.plate,
             status = excluded.status, valid_from = excluded.valid_from, valid_to = excluded.valid_to,
             allowed_here = excluded.allowed_here, updated_at = excluded.updated_at, cloud_id = excluded.cloud_id, version = excluded.version",
        params![
            person.id.0,
            person.code,
            party_kind_text(person.kind),
            person.name,
            record.plate,
            party_status_text(person.status),
            person.valid_from.map(millis_to_seconds),
            person.valid_to.map(millis_to_seconds),
            now_s,
            record.cloud_id,
            version,
            person.allowed_here,
        ],
    )?;
    mark_sync_pending(tx, "party", person.id.0, version, now_ms)?;
    // Đổi giữa hoạt động và bị cấm, ngưng (cấm rồi bỏ cấm): thẻ, mặt của người đó cũng phải đẩy lại. Khi bị cấm máy xóa cả
    // người lẫn thẻ, mặt; bỏ cấm mà chỉ đẩy hồ sơ thì người về lại máy nhưng mất thẻ và mặt.
    let new_status = party_status_text(person.status);
    if old_status
        .as_deref()
        .is_some_and(|old| (old == "active") != (new_status == "active"))
    {
        let credentials: Vec<(i64, i64)> = tx
            .prepare("SELECT id, version FROM credential WHERE party_id = ?1 AND method IN ('card', 'face')")?
            .query_map(params![person.id.0], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (credential, credential_version) in credentials {
            mark_sync_pending(tx, "credential", credential, credential_version, now_ms)?;
        }
    }
    Ok(ChangeOutcome::Applied)
}

fn apply_credential(
    tx: &Transaction<'_>,
    record: &CredentialRecord,
    now_s: i64,
    now_ms: i64,
) -> rusqlite::Result<ChangeOutcome> {
    let version = db_version(record.version);
    let party_kind: Option<String> = tx
        .query_row(
            "SELECT kind FROM party WHERE id = ?1",
            params![record.party_id.0],
            |row| row.get(0),
        )
        .optional()?;
    let Some(party_kind) = party_kind else {
        return Ok(ChangeOutcome::MissingParty(record.party_id));
    };
    if is_stale(
        tx,
        "SELECT version FROM credential WHERE id = ?1",
        params![record.id.0],
        version,
    )? {
        return Ok(ChangeOutcome::Skipped);
    }
    let status = credential_status_text(record.status);
    tx.execute(
        "INSERT INTO credential (id, party_id, party_kind, method, external_id, status, created_at, revoked_at, cloud_id, version)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, CASE WHEN ?6 = 'revoked' THEN ?7 END, ?8, ?9)
         ON CONFLICT (id) DO UPDATE SET
             party_id = excluded.party_id, party_kind = excluded.party_kind, method = excluded.method,
             external_id = excluded.external_id, status = excluded.status,
             revoked_at = CASE WHEN excluded.status = 'revoked' THEN COALESCE(credential.revoked_at, excluded.revoked_at) END,
             cloud_id = excluded.cloud_id, version = excluded.version",
        params![
            record.id.0,
            record.party_id.0,
            party_kind,
            method_text(record.method),
            record.external_id,
            status,
            now_s,
            record.cloud_id,
            version,
        ],
    )?;
    // Vân tay chưa đẩy xuống máy được (chưa có trong `SyncRecord`): không tạo dòng đồng bộ.
    match record.method {
        Method::Card | Method::Face => {
            mark_sync_pending(tx, "credential", record.id.0, version, now_ms)?
        }
        Method::Fingerprint => {}
    }
    Ok(ChangeOutcome::Applied)
}

fn apply_face(
    tx: &Transaction<'_>,
    record: &FaceRecord,
    now_s: i64,
    now_ms: i64,
) -> rusqlite::Result<ChangeOutcome> {
    let version = db_version(record.version);
    if is_stale(
        tx,
        "SELECT version FROM face_image WHERE credential_id = ?1",
        params![record.credential_id.0],
        version,
    )? {
        return Ok(ChangeOutcome::Skipped);
    }
    let (url, data): (Option<&str>, Option<&[u8]>) = match &record.source {
        FaceSource::Url(url) => (Some(url.as_str()), None),
        FaceSource::Bytes(bytes) => (None, Some(bytes.as_slice())),
    };
    tx.execute(
        "INSERT INTO face_image (credential_id, url, data, version, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (credential_id) DO UPDATE SET
             url = excluded.url, data = excluded.data, version = excluded.version, updated_at = excluded.updated_at",
        params![record.credential_id.0, url, data, version, now_s],
    )?;
    mark_sync_pending(tx, "credential", record.credential_id.0, version, now_ms)?;
    Ok(ChangeOutcome::Applied)
}

fn apply_pump(
    tx: &Transaction<'_>,
    record: &PumpRecord,
    now_s: i64,
) -> rusqlite::Result<ChangeOutcome> {
    let version = db_version(record.version);
    if is_stale(
        tx,
        "SELECT version FROM pump WHERE id = ?1",
        params![record.id.0],
        version,
    )? {
        return Ok(ChangeOutcome::Skipped);
    }
    tx.execute(
        "INSERT INTO pump (id, name, note, enabled, cloud_id, version, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (id) DO UPDATE SET
             name = excluded.name, note = excluded.note, enabled = excluded.enabled,
             cloud_id = excluded.cloud_id, version = excluded.version, updated_at = excluded.updated_at",
        params![record.id.0, record.name, record.note, record.enabled, record.cloud_id, version, now_s],
    )?;
    Ok(ChangeOutcome::Applied)
}

fn apply_sensor(
    tx: &Transaction<'_>,
    record: &SensorRecord,
    now_s: i64,
) -> rusqlite::Result<ChangeOutcome> {
    let version = db_version(record.version);
    if is_stale(
        tx,
        "SELECT version FROM sensor WHERE pump_id = ?1",
        params![record.pump_id.0],
        version,
    )? {
        return Ok(ChangeOutcome::Skipped);
    }
    tx.execute(
        "INSERT INTO sensor (serial, pump_id, com_port, baud, cloud_id, version, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (pump_id) DO UPDATE SET
             serial = excluded.serial, com_port = excluded.com_port, baud = excluded.baud,
             cloud_id = excluded.cloud_id, version = excluded.version, updated_at = excluded.updated_at",
        params![record.serial.0, record.pump_id.0, record.com_port, record.baud, record.cloud_id, version, now_s],
    )?;
    Ok(ChangeOutcome::Applied)
}

fn apply_terminal(
    tx: &Transaction<'_>,
    record: &TerminalRecord,
    now_s: i64,
    now_ms: i64,
) -> rusqlite::Result<ChangeOutcome> {
    let version = db_version(record.version);
    let terminal = record.id.as_str();
    if is_stale(
        tx,
        "SELECT version FROM terminal WHERE id = ?1",
        params![terminal],
        version,
    )? {
        return Ok(ChangeOutcome::Skipped);
    }
    let existed: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM terminal WHERE id = ?1)",
        params![terminal],
        |row| row.get(0),
    )?;
    tx.execute(
        "INSERT INTO terminal (id, pump_id, host, port, https, username, password, cloud_id, version, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT (id) DO UPDATE SET
             pump_id = excluded.pump_id, host = excluded.host, port = excluded.port, https = excluded.https,
             username = excluded.username, password = excluded.password,
             cloud_id = excluded.cloud_id, version = excluded.version, updated_at = excluded.updated_at",
        params![
            terminal,
            record.pump_id.0,
            record.host,
            record.port,
            record.https,
            record.username,
            record.password.expose(),
            record.cloud_id,
            version,
            now_s,
        ],
    )?;
    if !existed {
        // Máy mới: nhận TOÀN BỘ danh mục hiện có (không chỉ thay đổi mới).
        tx.execute(
            "INSERT INTO terminal_sync (terminal_id, kind, ref_id, desired_version, pushed_version, state, attempts, next_attempt_at, updated_at)
             SELECT ?1, 'party', id, version, 0, 'pending', 0, 0, ?2 FROM party WHERE 1
             ON CONFLICT DO NOTHING",
            params![terminal, now_ms],
        )?;
        tx.execute(
            "INSERT INTO terminal_sync (terminal_id, kind, ref_id, desired_version, pushed_version, state, attempts, next_attempt_at, updated_at)
             SELECT ?1, 'credential', id, version, 0, 'pending', 0, 0, ?2 FROM credential WHERE method IN ('card', 'face')
             ON CONFLICT DO NOTHING",
            params![terminal, now_ms],
        )?;
    }
    Ok(ChangeOutcome::Applied)
}

/// Bản ghi bị xóa trên server (chỉ biết mã bên server). Người, xe, thẻ không bị xóa khỏi DB của trạm (còn dùng cho lịch sử phiên)
/// mà bị đánh dấu ngưng, thu hồi để dịch vụ gỡ khỏi các máy chấm công. Làm lại nhiều lần không hại.
fn apply_gone(
    tx: &Transaction<'_>,
    kind: GoneKind,
    cloud_id: &str,
    now_s: i64,
    now_ms: i64,
) -> rusqlite::Result<ChangeOutcome> {
    match kind {
        GoneKind::Party => {
            let row: Option<(i64, i64, String)> = tx
                .query_row(
                    "SELECT id, version, status FROM party WHERE cloud_id = ?1",
                    params![cloud_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            let Some((id, version, status)) = row else {
                return Ok(ChangeOutcome::Skipped);
            };
            if status == "inactive" {
                return Ok(ChangeOutcome::Skipped);
            }
            let next = version.saturating_add(1);
            tx.execute(
                "UPDATE party SET status = 'inactive', version = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, next, now_s],
            )?;
            mark_sync_pending(tx, "party", id, next, now_ms)?;
            // Thẻ, mặt của người đó cũng thu hồi để gỡ khỏi máy.
            let credentials: Vec<(i64, i64, String)> = tx
                .prepare("SELECT id, version, method FROM credential WHERE party_id = ?1 AND status = 'active'")?
                .query_map(params![id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<rusqlite::Result<_>>()?;
            for (credential, credential_version, method) in credentials {
                let next = credential_version.saturating_add(1);
                tx.execute("UPDATE credential SET status = 'revoked', revoked_at = ?2, version = ?3 WHERE id = ?1", params![credential, now_s, next])?;
                if method != "fingerprint" {
                    mark_sync_pending(tx, "credential", credential, next, now_ms)?;
                }
            }
            Ok(ChangeOutcome::Applied)
        }
        GoneKind::Credential => {
            let row: Option<(i64, i64, String, String)> = tx
                .query_row(
                    "SELECT id, version, status, method FROM credential WHERE cloud_id = ?1",
                    params![cloud_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()?;
            let Some((id, version, status, method)) = row else {
                return Ok(ChangeOutcome::Skipped);
            };
            if status == "revoked" {
                return Ok(ChangeOutcome::Skipped);
            }
            let next = version.saturating_add(1);
            tx.execute("UPDATE credential SET status = 'revoked', revoked_at = ?2, version = ?3 WHERE id = ?1", params![id, now_s, next])?;
            if method != "fingerprint" {
                mark_sync_pending(tx, "credential", id, next, now_ms)?;
            }
            Ok(ChangeOutcome::Applied)
        }
        GoneKind::Pump => {
            let id: Option<i64> = tx
                .query_row(
                    "SELECT id FROM pump WHERE cloud_id = ?1",
                    params![cloud_id],
                    |r| r.get(0),
                )
                .optional()?;
            id.map_or(Ok(ChangeOutcome::Skipped), |id| {
                apply_removed(tx, &Removed::Pump(PumpId(id)))
            })
        }
        GoneKind::Sensor => {
            let pump: Option<i64> = tx
                .query_row(
                    "SELECT pump_id FROM sensor WHERE cloud_id = ?1",
                    params![cloud_id],
                    |r| r.get(0),
                )
                .optional()?;
            pump.map_or(Ok(ChangeOutcome::Skipped), |pump| {
                apply_removed(tx, &Removed::Sensor(PumpId(pump)))
            })
        }
        GoneKind::Terminal => {
            let id: Option<String> = tx
                .query_row(
                    "SELECT id FROM terminal WHERE cloud_id = ?1",
                    params![cloud_id],
                    |r| r.get(0),
                )
                .optional()?;
            id.map_or(Ok(ChangeOutcome::Skipped), |id| {
                apply_removed(tx, &Removed::Terminal(TerminalId::new(id)))
            })
        }
    }
}

fn apply_removed(tx: &Transaction<'_>, removed: &Removed) -> rusqlite::Result<ChangeOutcome> {
    let deleted = match removed {
        Removed::Terminal(id) => remove_terminal(tx, id.as_str())?,
        Removed::Sensor(pump) => {
            tx.execute("DELETE FROM sensor WHERE pump_id = ?1", params![pump.0])?
        }
        Removed::Pump(id) => {
            // Gỡ trụ thì gỡ luôn cảm biến và máy chấm công của nó.
            let terminals: Vec<String> = tx
                .prepare("SELECT id FROM terminal WHERE pump_id = ?1")?
                .query_map(params![id.0], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for terminal in &terminals {
                remove_terminal(tx, terminal)?;
            }
            tx.execute("DELETE FROM sensor WHERE pump_id = ?1", params![id.0])?;
            tx.execute("DELETE FROM pump WHERE id = ?1", params![id.0])?
        }
    };
    Ok(if deleted > 0 {
        ChangeOutcome::Applied
    } else {
        ChangeOutcome::Skipped
    })
}

fn remove_terminal(tx: &Transaction<'_>, id: &str) -> rusqlite::Result<usize> {
    tx.execute(
        "DELETE FROM terminal_sync WHERE terminal_id = ?1",
        params![id],
    )?;
    tx.execute("DELETE FROM terminal WHERE id = ?1", params![id])
}

/// Đặt dòng đồng bộ của bản ghi này về `pending` cho MỌI máy chấm công hiện có.
///
/// `desired_version` chỉ tăng (không bao giờ lùi); dòng `synced`, `failed` hay `dead` đều quay về `pending` với bộ đếm lỗi làm lại từ 0.
fn mark_sync_pending(
    tx: &Transaction<'_>,
    kind: &str,
    ref_id: i64,
    version: i64,
    now_ms: i64,
) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO terminal_sync (terminal_id, kind, ref_id, desired_version, pushed_version, state, attempts, next_attempt_at, updated_at)
         SELECT id, ?1, ?2, ?3, 0, 'pending', 0, 0, ?4 FROM terminal WHERE 1
         ON CONFLICT (terminal_id, kind, ref_id) DO UPDATE SET
             desired_version = MAX(terminal_sync.desired_version, excluded.desired_version),
             state = 'pending', attempts = 0, next_attempt_at = 0, last_error = NULL, updated_at = excluded.updated_at",
        params![kind, ref_id, version, now_ms],
    )?;
    Ok(())
}

// ---- đọc cấu hình trạm ---------------------------------------------------------------------------

fn load_pumps(connection: &Connection) -> rusqlite::Result<Vec<PumpRecord>> {
    let mut statement = connection.prepare_cached(
        "SELECT id, name, note, enabled, cloud_id, version FROM pump ORDER BY id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(PumpRecord {
            id: PumpId(row.get(0)?),
            name: row.get(1)?,
            note: row.get(2)?,
            enabled: row.get(3)?,
            cloud_id: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
            version: row.get::<_, i64>(5).map(version_from_db)?,
        })
    })?;
    rows.collect()
}

fn load_sensors(connection: &Connection) -> rusqlite::Result<Vec<SensorRecord>> {
    let mut statement = connection.prepare_cached(
        "SELECT serial, pump_id, com_port, baud, cloud_id, version FROM sensor ORDER BY pump_id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(SensorRecord {
            serial: SensorSerial(row.get(0)?),
            pump_id: PumpId(row.get(1)?),
            com_port: row.get(2)?,
            baud: row.get(3)?,
            cloud_id: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
            version: row.get::<_, i64>(5).map(version_from_db)?,
        })
    })?;
    rows.collect()
}

fn load_terminals(connection: &Connection) -> rusqlite::Result<Vec<TerminalRecord>> {
    let mut statement = connection.prepare_cached(
        "SELECT id, pump_id, host, port, https, username, password, cloud_id, version FROM terminal ORDER BY id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(TerminalRecord {
            id: TerminalId::new(row.get::<_, String>(0)?),
            pump_id: PumpId(row.get(1)?),
            host: row.get(2)?,
            port: row.get(3)?,
            https: row.get(4)?,
            username: row.get(5)?,
            password: Secret::new(row.get::<_, String>(6)?),
            cloud_id: row.get::<_, Option<String>>(7)?.unwrap_or_default(),
            version: row.get::<_, i64>(8).map(version_from_db)?,
        })
    })?;
    rows.collect()
}

/// Cột `version` sang `u64` (đã ràng buộc không âm khi ghi; số âm do sửa tay thì về 0).
fn version_from_db(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

// ---- dòng đồng bộ ---------------------------------------------------------------------------------

/// Một dòng `terminal_sync` kèm trạng thái của bản ghi nó nhắc tới, chưa đổi kiểu.
struct RawSync {
    terminal: String,
    kind: String,
    ref_id: i64,
    desired: i64,
    pushed: i64,
    attempts: i64,
    party_status: Option<String>,
    credential_status: Option<String>,
    credential_method: Option<String>,
    /// Trạng thái của người sở hữu credential (credential của người không còn hoạt động thì không được đẩy).
    credential_party_status: Option<String>,
}

/// `None` nếu dòng nhắc tới thứ chưa đồng bộ được (vân tay).
fn into_sync_row(raw: RawSync) -> PortResult<Option<SyncRow>> {
    let (record, action) = match raw.kind.as_str() {
        "party" => {
            let status = raw.party_status.as_deref().ok_or_else(|| orphan(&raw))?;
            let action = match party_status_from_text(status)? {
                station_core::PartyStatus::Active => SyncAction::Upsert,
                station_core::PartyStatus::Blocked | station_core::PartyStatus::Inactive => {
                    SyncAction::Delete
                }
            };
            (SyncRecord::Person(PartyId(raw.ref_id)), action)
        }
        "credential" => {
            let status = raw
                .credential_status
                .as_deref()
                .ok_or_else(|| orphan(&raw))?;
            let method = raw
                .credential_method
                .as_deref()
                .ok_or_else(|| orphan(&raw))?;
            let owner_status = raw
                .credential_party_status
                .as_deref()
                .ok_or_else(|| orphan(&raw))?;
            // Credential chỉ được đẩy khi cả nó lẫn chủ của nó còn hoạt động: máy đòi có người trước rồi mới nhận thẻ và mặt.
            let action = match (
                credential_status_from_text(status)?,
                party_status_from_text(owner_status)?,
            ) {
                (station_core::CredentialStatus::Active, station_core::PartyStatus::Active) => {
                    SyncAction::Upsert
                }
                (station_core::CredentialStatus::Revoked, _)
                | (_, station_core::PartyStatus::Blocked | station_core::PartyStatus::Inactive) => {
                    SyncAction::Delete
                }
            };
            let id = CredentialId(raw.ref_id);
            match method_from_text(method)? {
                Method::Card => (SyncRecord::Card(id), action),
                Method::Face => (SyncRecord::Face(id), action),
                Method::Fingerprint => return Ok(None),
            }
        }
        other => {
            return Err(PortError::invalid_data(format!(
                "terminal_sync.kind lạ: {other:?}"
            )));
        }
    };
    let pushed = u64_from_db(raw.pushed, "pushed_version")?;
    Ok(Some(SyncRow {
        key: SyncKey {
            terminal: TerminalId::new(raw.terminal),
            record,
        },
        action,
        desired_version: u64_from_db(raw.desired, "desired_version")?,
        // 0 nghĩa là máy chưa từng có bản ghi này.
        pushed_version: if pushed == 0 { None } else { Some(pushed) },
        attempts: u32_from_db(raw.attempts, "attempts")?,
    }))
}

fn orphan(raw: &RawSync) -> PortError {
    PortError::not_found(format!(
        "dòng đồng bộ ({}, {}) nhắc tới bản ghi không còn trong danh mục",
        raw.kind, raw.ref_id
    ))
}

fn sync_not_found(key: &SyncKey) -> PortError {
    PortError::not_found(format!("không có dòng đồng bộ {key:?}"))
}

// ---- dựng lệnh xuống máy chấm công -----------------------------------------------------------------

impl SqliteStore {
    fn person_command(
        &self,
        id: PartyId,
        action: SyncAction,
    ) -> PortResult<Option<TerminalCommand>> {
        let person = self.with_connection(|connection| {
            connection
                .query_row(
                    "SELECT code, name, valid_from, valid_to FROM party WHERE id = ?1",
                    params![id.0],
                    |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, Option<i64>>(2)?,
                            row.get::<_, Option<i64>>(3)?,
                        ))
                    },
                )
                .optional()
        })?;
        let (code, name, valid_from, valid_to) =
            person.ok_or_else(|| PortError::not_found(format!("không có người {}", id.0)))?;
        Ok(Some(match action {
            SyncAction::Upsert => TerminalCommand::UpsertPerson {
                employee_no: code,
                name,
                valid_from: seconds_to_time(valid_from)?,
                valid_to: seconds_to_time(valid_to)?,
            },
            SyncAction::Delete => TerminalCommand::DeletePerson { employee_no: code },
        }))
    }

    /// Mã nhân viên (chủ sở hữu) và mã số của một credential.
    fn credential_owner(&self, id: CredentialId) -> PortResult<(String, String)> {
        let owner = self.with_connection(|connection| {
            connection
                .query_row(
                    "SELECT p.code, c.external_id FROM credential c JOIN party p ON p.id = c.party_id WHERE c.id = ?1",
                    params![id.0],
                    |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
                )
                .optional()
        })?;
        owner.ok_or_else(|| PortError::not_found(format!("không có credential {}", id.0)))
    }

    fn card_command(
        &self,
        id: CredentialId,
        action: SyncAction,
    ) -> PortResult<Option<TerminalCommand>> {
        let (employee_no, card_no) = self.credential_owner(id)?;
        Ok(Some(match action {
            SyncAction::Upsert => TerminalCommand::UpsertCard {
                employee_no,
                card_no,
            },
            SyncAction::Delete => TerminalCommand::DeleteCard { card_no },
        }))
    }

    fn face_command(
        &self,
        id: CredentialId,
        action: SyncAction,
    ) -> PortResult<Option<TerminalCommand>> {
        let (employee_no, _external_id) = self.credential_owner(id)?;
        match action {
            SyncAction::Delete => Ok(Some(TerminalCommand::DeleteFace { employee_no })),
            SyncAction::Upsert => {
                let image = self.with_connection(|connection| {
                    connection
                        .query_row(
                            "SELECT url, data FROM face_image WHERE credential_id = ?1",
                            params![id.0],
                            |row| {
                                Ok((
                                    row.get::<_, Option<String>>(0)?,
                                    row.get::<_, Option<Vec<u8>>>(1)?,
                                ))
                            },
                        )
                        .optional()
                })?;
                // Chưa có ảnh thì chưa dựng được lệnh: để dòng lại, không phải lỗi.
                Ok(image.and_then(|(url, data)| {
                    let source = match (url, data) {
                        (Some(url), _) => FaceSource::Url(url),
                        (None, Some(bytes)) => FaceSource::Bytes(bytes),
                        (None, None) => return None,
                    };
                    Some(TerminalCommand::UpsertFace {
                        employee_no,
                        image: source,
                    })
                }))
            }
        }
    }
}

fn seconds_to_time(seconds: Option<i64>) -> PortResult<Option<TimeMs>> {
    seconds
        .map(|value| u64_from_db(value, "thời gian").map(|secs| TimeMs(secs.saturating_mul(1000))))
        .transpose()
}

/// Mô tả ngắn một thay đổi để ghi nhật ký (không có mật khẩu hay dữ liệu cá nhân).
fn change_label(change: &Change) -> &'static str {
    match change {
        Change::Terminal(_) => "máy chấm công",
        Change::Pump(_) => "trụ",
        Change::Sensor(_) => "cảm biến",
        _ => "bản ghi danh mục",
    }
}

// ---- nhật ký thay đổi từ server -------------------------------------------------------------------

/// Trạng thái của một bản ghi TRƯỚC khi áp thay đổi: có sẵn chưa, và các giá trị để so ra "đã đổi gì".
struct Before {
    existed: bool,
    /// Các trường so sánh: (tên trường, giá trị cũ).
    fields: Vec<(&'static str, String)>,
    /// Mã hiển thị của bản ghi đã có (dùng cho thay đổi xóa, vì server chỉ gửi mã bên server).
    code: Option<String>,
}

fn text_of(value: rusqlite::types::Value) -> String {
    match value {
        rusqlite::types::Value::Null => String::new(),
        rusqlite::types::Value::Integer(n) => n.to_string(),
        rusqlite::types::Value::Real(n) => n.to_string(),
        rusqlite::types::Value::Text(t) => t,
        rusqlite::types::Value::Blob(_) => String::new(),
    }
}

/// Đọc các cột `columns` của dòng khớp `sql` (một tham số), theo thứ tự cột.
fn read_row(
    tx: &Transaction<'_>,
    sql: &str,
    key: impl rusqlite::ToSql,
    columns: usize,
) -> rusqlite::Result<Option<Vec<String>>> {
    tx.query_row(sql, [key], |row| {
        (0..columns)
            .map(|i| row.get::<_, rusqlite::types::Value>(i).map(text_of))
            .collect()
    })
    .optional()
}

fn describe_before(tx: &Transaction<'_>, change: &Change) -> rusqlite::Result<Option<Before>> {
    let fields = |names: &[&'static str], row: Option<Vec<String>>| -> Before {
        row.map_or(
            Before {
                existed: false,
                fields: Vec::new(),
                code: None,
            },
            |values| Before {
                existed: true,
                fields: names.iter().copied().zip(values).collect(),
                code: None,
            },
        )
    };
    Ok(Some(match change {
        Change::Party(record) => fields(
            &["tên", "biển số", "trạng thái"],
            read_row(
                tx,
                "SELECT name, COALESCE(plate, ''), status FROM party WHERE id = ?1",
                record.person.id.0,
                3,
            )?,
        ),
        Change::Credential(record) => fields(
            &["mã thẻ", "trạng thái"],
            read_row(
                tx,
                "SELECT external_id, status FROM credential WHERE id = ?1",
                record.id.0,
                2,
            )?,
        ),
        Change::Face(record) => fields(
            &[],
            read_row(
                tx,
                "SELECT version FROM face_image WHERE credential_id = ?1",
                record.credential_id.0,
                1,
            )?,
        ),
        Change::Pump(record) => fields(
            &["tên", "bật"],
            read_row(
                tx,
                "SELECT name, enabled FROM pump WHERE id = ?1",
                record.id.0,
                2,
            )?,
        ),
        Change::Sensor(record) => fields(
            &["cổng COM", "serial"],
            read_row(
                tx,
                "SELECT com_port, serial FROM sensor WHERE pump_id = ?1",
                record.pump_id.0,
                2,
            )?,
        ),
        Change::Terminal(record) => fields(
            &["địa chỉ", "cổng"],
            read_row(
                tx,
                "SELECT host, port FROM terminal WHERE id = ?1",
                record.id.as_str(),
                2,
            )?,
        ),
        Change::Removed(_) => return Ok(None),
        Change::Gone { kind, cloud_id, .. } => {
            let (sql, cols) = match kind {
                GoneKind::Party => ("SELECT code FROM party WHERE cloud_id = ?1", 1),
                GoneKind::Credential => {
                    ("SELECT external_id FROM credential WHERE cloud_id = ?1", 1)
                }
                GoneKind::Pump => ("SELECT name FROM pump WHERE cloud_id = ?1", 1),
                GoneKind::Sensor => ("SELECT com_port FROM sensor WHERE cloud_id = ?1", 1),
                GoneKind::Terminal => ("SELECT host FROM terminal WHERE cloud_id = ?1", 1),
            };
            let row = read_row(tx, sql, cloud_id.as_str(), cols)?;
            Before {
                existed: row.is_some(),
                fields: Vec::new(),
                code: row.and_then(|v| v.into_iter().next()),
            }
        }
    }))
}

/// Ghi ra nhật ký một dòng cho thay đổi vừa áp xong (không ghi dữ liệu nhạy cảm như mật khẩu).
fn record_sync_log(change: &Change, before: &Before, now_ms: i64) {
    let diff = |pairs: Vec<(&'static str, String)>| -> String {
        before
            .fields
            .iter()
            .zip(pairs)
            .filter(|((_, old), (_, new))| old != new)
            .map(|((name, old), (_, new))| format!("{name}: {old} thành {new}"))
            .collect::<Vec<_>>()
            .join("; ")
    };
    let (entity, code, action, detail): (&str, String, &str, String) = match change {
        Change::Party(r) => {
            let kind = if r.person.kind == station_core::PartyKind::Vehicle {
                "xe"
            } else {
                "người"
            };
            let new = vec![
                ("tên", r.person.name.clone()),
                ("biển số", r.plate.clone().unwrap_or_default()),
                ("trạng thái", party_status_text(r.person.status).to_string()),
            ];
            (
                kind,
                r.person.code.clone(),
                if before.existed { "sua" } else { "them" },
                if before.existed {
                    diff(new)
                } else {
                    r.person.name.clone()
                },
            )
        }
        Change::Credential(r) => {
            let new = vec![
                ("mã thẻ", r.external_id.clone()),
                ("trạng thái", credential_status_text(r.status).to_string()),
            ];
            let kind = if r.method == station_core::Method::Face {
                "mặt"
            } else {
                "thẻ"
            };
            (
                kind,
                r.external_id.clone(),
                if before.existed { "sua" } else { "them" },
                if before.existed {
                    diff(new)
                } else {
                    String::new()
                },
            )
        }
        Change::Face(r) => (
            "mặt",
            format!("#{}", r.credential_id.0),
            if before.existed { "sua" } else { "them" },
            "ảnh khuôn mặt".to_string(),
        ),
        Change::Pump(r) => {
            let new = vec![
                ("tên", r.name.clone()),
                ("bật", i64::from(r.enabled).to_string()),
            ];
            (
                "trụ",
                r.name.clone(),
                if before.existed { "sua" } else { "them" },
                if before.existed {
                    diff(new)
                } else {
                    String::new()
                },
            )
        }
        Change::Sensor(r) => {
            let new = vec![
                ("cổng COM", r.com_port.clone()),
                ("serial", r.serial.0.to_string()),
            ];
            (
                "cảm biến",
                r.com_port.clone(),
                if before.existed { "sua" } else { "them" },
                if before.existed {
                    diff(new)
                } else {
                    String::new()
                },
            )
        }
        Change::Terminal(r) => {
            let new = vec![("địa chỉ", r.host.clone()), ("cổng", r.port.to_string())];
            (
                "máy chấm công",
                r.host.clone(),
                if before.existed { "sua" } else { "them" },
                if before.existed {
                    diff(new)
                } else {
                    String::new()
                },
            )
        }
        Change::Removed(_) => return,
        Change::Gone { kind, cloud_id, .. } => {
            let entity = match kind {
                GoneKind::Party => "người hoặc xe",
                GoneKind::Credential => "thẻ",
                GoneKind::Pump => "trụ",
                GoneKind::Sensor => "cảm biến",
                GoneKind::Terminal => "máy chấm công",
            };
            (
                entity,
                before.code.clone().unwrap_or_else(|| cloud_id.clone()),
                "xoa",
                "đã xóa trên server, gỡ khỏi máy chấm công".to_string(),
            )
        }
    };
    // Sửa mà không có gì khác (server chỉ tăng phiên bản): không ghi cho đỡ rối.
    if action == "sua" && detail.is_empty() {
        return;
    }
    // Không lưu vào DB: dịch vụ ghi ra nhật ký, dev-console đọc và hiện lên giao diện. Định dạng cố định để công cụ đọc được.
    log::info!("thay đổi từ server | {now_ms} | {entity} | {code} | {action} | {detail}");
}
