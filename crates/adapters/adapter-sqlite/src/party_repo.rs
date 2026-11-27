//! Cài `PartyRepo` bằng SQLite: ghi danh mục và cấu hình trạm, cursor, và các dòng đồng bộ xuống máy chấm công (`terminal_sync`).
//!
//! **`apply` là một giao dịch:** ghi danh mục, đặt các dòng `terminal_sync` về `pending` và dời cursor cùng lúc. Lỗi giữa chừng thì không có gì
//! được ghi, cursor không dời (xem [`SqliteStore::apply`]).
//!
//! **Chỉ áp bản mới hơn:** bản ghi có `version` thấp hơn hoặc bằng bản đang có thì bỏ qua (áp lại không hại). `version` từ server phải từ 1 trở lên.
//!
//! **Đồng bộ xuống máy theo từng NGƯỜI:** `terminal_sync` chỉ có dòng `kind = 'party'` (một dòng cho mỗi cặp máy và người); thẻ, mặt không có dòng
//! riêng. Người hoặc credential của người đổi (`apply`) thì dòng của người đó trên MỌI máy về `pending`. Cột `pushed_fingerprint` ghi dấu vân tay
//! của trạng thái đã đẩy thành công; `person_state` dựng trạng thái MONG MUỐN từ danh mục cục bộ để `sync-planner` băm và so. Máy mới (vừa thêm)
//! nhận dòng cho TOÀN BỘ người hiện có, chưa có dấu vân tay nên đẩy đủ. Bản ghi máy có `resync_seq` TĂNG (người vận hành bấm "đẩy lại" trên
//! admin) cũng đưa mọi người của riêng máy đó về như vậy.
//!
//! **Đường chuyển trạng thái của `terminal_sync`** do trigger `trg_terminal_sync_guard` giữ (`pending -> synced | failed`, `failed -> pending | dead`,
//! `dead -> pending`, `synced -> pending`); adapter đi đúng đường đó, ví dụ `failed -> pending -> synced`, và chuyển trái luật thì báo `Conflict`.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use station_core::{
    CredentialId, Method, PartyId, PortError, PortResult, PumpId, Secret, SensorSerial,
    TerminalFace, TerminalId, TerminalPerson, TimeMs,
};
use station_ports::master_data_source::{
    Change, CredentialRecord, Cursor, FaceRecord, FaceSource, GoneKind, PartyRecord, PullBatch,
    PumpRecord, Removed, SensorRecord, TerminalRecord,
};
use station_ports::party_repo::{ApplyReport, PartyRepo, PumpSetup, SyncFailure, SyncKey, SyncRow};

use crate::SqliteStore;
use crate::convert::{
    credential_status_text, method_text, millis_to_seconds, party_kind_text,
    party_status_from_text, party_status_text, time_to_db, u32_from_db, u64_from_db, u64_to_db,
};

/// Kết quả áp một thay đổi.
enum ChangeOutcome {
    Applied,
    /// Bản đang có mới hơn hoặc bằng (hoặc thứ cần gỡ đã không còn).
    Skipped,
    /// Credential nhắc tới một người chưa có trong DB.
    MissingParty(PartyId),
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
                "SELECT terminal_id, ref_id, desired_version, pushed_fingerprint, attempts
                 FROM terminal_sync
                 WHERE kind = 'party' AND state IN ('pending', 'failed') AND next_attempt_at <= ?1
                 ORDER BY terminal_id, ref_id
                 LIMIT ?2",
            )?;
            let rows = statement.query_map(params![now, limit], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, i64>(4)?,
                ))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?;

        raw_rows
            .into_iter()
            .map(|(terminal, party, generation, fingerprint, attempts)| {
                Ok(SyncRow {
                    key: SyncKey {
                        terminal: TerminalId::new(terminal),
                        party: PartyId(party),
                    },
                    generation: u64_from_db(generation, "desired_version")?,
                    pushed_fingerprint: fingerprint,
                    attempts: u32_from_db(attempts, "attempts")?,
                })
            })
            .collect()
    }

    fn person_state(&self, party: PartyId) -> PortResult<TerminalPerson> {
        type PersonRow = (String, String, String, Option<i64>, Option<i64>);
        let (person, cards, face) = self.with_connection(|connection| {
            let person: Option<PersonRow> = connection
                .query_row(
                    "SELECT code, name, status, valid_from, valid_to FROM party WHERE id = ?1",
                    params![party.0],
                    |row| {
                        Ok((
                            row.get(0)?,
                            row.get(1)?,
                            row.get(2)?,
                            row.get(3)?,
                            row.get(4)?,
                        ))
                    },
                )
                .optional()?;
            // Các thẻ NFC đang hoạt động (cùng số thẻ chỉ tính một lần).
            let cards: Vec<String> = connection
                .prepare_cached(
                    "SELECT DISTINCT external_id FROM credential
                     WHERE party_id = ?1 AND method = 'card' AND status = 'active' ORDER BY external_id",
                )?
                .query_map(params![party.0], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            // Mặt đang hoạt động: máy giữ một mặt cho mỗi người, nên nhiều mặt cùng hoạt động thì lấy mặt mới nhất (id lớn nhất).
            let face: Option<(i64, i64, Option<i64>)> = connection
                .query_row(
                    "SELECT c.id, c.version, fi.version
                     FROM credential c LEFT JOIN face_image fi ON fi.credential_id = c.id
                     WHERE c.party_id = ?1 AND c.method = 'face' AND c.status = 'active'
                     ORDER BY c.id DESC LIMIT 1",
                    params![party.0],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .optional()?;
            Ok((person, cards, face))
        })?;
        let (code, name, status, valid_from, valid_to) =
            person.ok_or_else(|| PortError::not_found(format!("không có người {}", party.0)))?;
        let face = face
            .map(|(credential, version, image_version)| {
                Ok::<_, PortError>(TerminalFace {
                    credential: CredentialId(credential),
                    version: u64_from_db(version, "credential.version")?,
                    image_version: image_version
                        .map(|v| u64_from_db(v, "face_image.version"))
                        .transpose()?,
                })
            })
            .transpose()?;
        Ok(TerminalPerson {
            id: party,
            code,
            name,
            status: party_status_from_text(&status)?,
            valid_from: seconds_to_time(valid_from)?,
            valid_to: seconds_to_time(valid_to)?,
            cards,
            face,
        })
    }

    fn face_source(&self, credential: CredentialId) -> PortResult<Option<FaceSource>> {
        let image = self.with_connection(|connection| {
            connection
                .query_row(
                    "SELECT url, data FROM face_image WHERE credential_id = ?1",
                    params![credential.0],
                    |row| {
                        Ok((
                            row.get::<_, Option<String>>(0)?,
                            row.get::<_, Option<Vec<u8>>>(1)?,
                        ))
                    },
                )
                .optional()
        })?;
        Ok(image.and_then(|(url, data)| match (url, data) {
            (Some(url), _) => Some(FaceSource::Url(url)),
            (None, Some(bytes)) => Some(FaceSource::Bytes(bytes)),
            (None, None) => None,
        }))
    }

    fn forget_pushed(&self, key: &SyncKey) -> PortResult<()> {
        let terminal = key.terminal.as_str();
        let changed = self.with_connection(|connection| {
            connection.execute(
                "UPDATE terminal_sync SET pushed_fingerprint = NULL
                 WHERE terminal_id = ?1 AND kind = 'party' AND ref_id = ?2",
                params![terminal, key.party.0],
            )
        })?;
        if changed == 0 {
            return Err(sync_not_found(key));
        }
        Ok(())
    }

    fn mark_synced(
        &self,
        key: &SyncKey,
        fingerprint: &str,
        generation: u64,
        at: TimeMs,
    ) -> PortResult<()> {
        let generation = u64_to_db(generation, "thế hệ đã đẩy")?;
        let at = time_to_db(at)?;
        let terminal = key.terminal.as_str();
        let changed = self.with_connection(|connection| {
            let transaction = connection.unchecked_transaction()?;
            // `failed -> synced` bị trigger cấm: phải qua `pending`.
            transaction.execute(
                "UPDATE terminal_sync SET state = 'pending'
                 WHERE terminal_id = ?1 AND kind = 'party' AND ref_id = ?2 AND state = 'failed'",
                params![terminal, key.party.0],
            )?;
            // Người đã đổi tiếp trong lúc đẩy (thế hệ cao hơn lần đọc) thì vẫn `pending` để đẩy lại; dấu vân tay đã đẩy vẫn được ghi
            // (đó là thứ máy đang có thật).
            let changed = transaction.execute(
                "UPDATE terminal_sync
                 SET pushed_fingerprint = ?3, pushed_version = ?4,
                     state = CASE WHEN ?4 >= desired_version THEN 'synced' ELSE 'pending' END,
                     attempts = 0, last_error = NULL, updated_at = ?5
                 WHERE terminal_id = ?1 AND kind = 'party' AND ref_id = ?2",
                params![terminal, key.party.0, fingerprint, generation, at],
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
        let terminal = key.terminal.as_str();
        let party = key.party.0;
        let (retry_at, dead) = match failure {
            SyncFailure::RetryAt(retry_at) => (time_to_db(retry_at)?, false),
            SyncFailure::Dead => (at, true),
        };
        let changed = self.with_connection(|connection| {
            let transaction = connection.unchecked_transaction()?;
            // `pending -> dead` bị trigger cấm: phải thử và lỗi (`failed`) trước.
            let changed = transaction.execute(
                "UPDATE terminal_sync
                 SET state = 'failed', attempts = attempts + 1, last_error = ?3, next_attempt_at = ?4, updated_at = ?5
                 WHERE terminal_id = ?1 AND kind = 'party' AND ref_id = ?2",
                params![terminal, party, error, retry_at, at],
            )?;
            if changed > 0 && dead {
                transaction.execute(
                    "UPDATE terminal_sync SET state = 'dead'
                     WHERE terminal_id = ?1 AND kind = 'party' AND ref_id = ?2",
                    params![terminal, party],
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

    fn begin_terminal_cleanup(&self, terminal: &TerminalId) -> PortResult<Vec<PartyId>> {
        let terminal = terminal.as_str();
        let parties = self.with_connection(|connection| {
            let transaction = connection.unchecked_transaction()?;
            forget_everything_pushed(&transaction, terminal)?;
            let parties = transaction
                .prepare(
                    "SELECT ref_id FROM terminal_sync WHERE terminal_id = ?1 AND kind = 'party' ORDER BY ref_id",
                )?
                .query_map(params![terminal], |row| row.get::<_, i64>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            transaction.commit()?;
            Ok(parties)
        })?;
        Ok(parties.into_iter().map(PartyId).collect())
    }

    fn remove_disabled_pump(&self, pump: PumpId) -> PortResult<bool> {
        self.with_connection(|connection| {
            let transaction = connection.unchecked_transaction()?;
            let disabled: bool = transaction.query_row(
                "SELECT EXISTS(SELECT 1 FROM pump WHERE id = ?1 AND enabled = 0)",
                params![pump.0],
                |row| row.get(0),
            )?;
            if disabled {
                apply_removed(&transaction, &Removed::Pump(pump))?;
            }
            transaction.commit()?;
            Ok(disabled)
        })
    }

    fn requeue_dead_sync_for(&self, terminal: &TerminalId, at: TimeMs) -> PortResult<usize> {
        let at = time_to_db(at)?;
        let terminal = terminal.as_str();
        self.with_connection(|connection| {
            connection.execute(
                "UPDATE terminal_sync
                 SET state = 'pending', attempts = 0, next_attempt_at = 0, updated_at = ?1
                 WHERE state = 'dead' AND terminal_id = ?2",
                params![at, terminal],
            )
        })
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
    tx.execute(
        "INSERT INTO party (id, code, kind, name, plate, status, valid_from, valid_to, created_at, updated_at, cloud_id, version)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, ?10, ?11)
         ON CONFLICT (id) DO UPDATE SET
             code = excluded.code, kind = excluded.kind, name = excluded.name, plate = excluded.plate,
             status = excluded.status, valid_from = excluded.valid_from, valid_to = excluded.valid_to,
             updated_at = excluded.updated_at, cloud_id = excluded.cloud_id, version = excluded.version",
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
        ],
    )?;
    // Đơn vị đồng bộ là người: đổi trạng thái (cấm, bỏ cấm), tên, hiệu lực... chỉ cần đặt dòng của người này về `pending`; chu kỳ đẩy so lại
    // dấu vân tay mong muốn (gồm cả thẻ và mặt) với dấu vân tay đã đẩy nên không cần nhớ "máy đã xóa gì".
    mark_party_pending(tx, person.id.0, now_ms)?;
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
    // Chủ cũ của credential (nếu đã có): credential đổi chủ thì người chủ cũ cũng phải được đẩy lại.
    let old_party: Option<i64> = tx
        .query_row(
            "SELECT party_id FROM credential WHERE id = ?1",
            params![record.id.0],
            |row| row.get(0),
        )
        .optional()?;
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
    // Vân tay chưa đẩy xuống máy được (chưa nằm trong trạng thái mong muốn của người): không đánh dấu gì.
    match record.method {
        Method::Card | Method::Face => {
            mark_party_pending(tx, record.party_id.0, now_ms)?;
            if let Some(old) = old_party.filter(|old| *old != record.party_id.0) {
                mark_party_pending(tx, old, now_ms)?;
            }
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
    // Ảnh đổi: đẩy lại người sở hữu credential mặt này.
    let owner: Option<i64> = tx
        .query_row(
            "SELECT party_id FROM credential WHERE id = ?1",
            params![record.credential_id.0],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(owner) = owner {
        mark_party_pending(tx, owner, now_ms)?;
    }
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
    // `None`: máy chưa từng có ở trạm.
    let known_resync: Option<i64> = tx
        .query_row(
            "SELECT resync_seq FROM terminal WHERE id = ?1",
            params![terminal],
            |row| row.get(0),
        )
        .optional()?;
    // Máy chấm công của một trụ đã tắt (đang chờ dọn) được lắp sang trụ này: trụ mới lấy địa chỉ đó và KHÔNG dọn máy nữa, nếu không
    // lệnh dọn của trụ cũ sẽ xóa người của trụ mới. Trụ đang bật mà trùng địa chỉ thì vẫn bị ràng buộc UNIQUE chặn như trước.
    let taken_over: Vec<String> = tx
        .prepare(
            "SELECT t.id FROM terminal t JOIN pump p ON p.id = t.pump_id
             WHERE t.host = ?1 AND t.port = ?2 AND t.id <> ?3 AND t.pump_id <> ?4 AND p.enabled = 0
               AND EXISTS (SELECT 1 FROM pump mine WHERE mine.id = ?4 AND mine.enabled = 1)",
        )?
        .query_map(
            params![record.host, record.port, terminal, record.pump_id.0],
            |row| row.get(0),
        )?
        .collect::<rusqlite::Result<_>>()?;
    for old in &taken_over {
        remove_terminal(tx, old)?;
    }
    tx.execute(
        "INSERT INTO terminal (id, pump_id, host, port, https, username, password, cloud_id, version, updated_at, resync_seq)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT (id) DO UPDATE SET
             pump_id = excluded.pump_id, host = excluded.host, port = excluded.port, https = excluded.https,
             username = excluded.username, password = excluded.password,
             cloud_id = excluded.cloud_id, version = excluded.version, updated_at = excluded.updated_at,
             resync_seq = excluded.resync_seq",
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
            db_version(record.resync_seq),
        ],
    )?;
    match known_resync {
        // Máy mới: nhận TOÀN BỘ danh mục hiện có (không chỉ thay đổi mới).
        None => queue_missing_parties(tx, terminal, now_ms)?,
        // Người vận hành yêu cầu đẩy lại (máy mới thay, bị xóa sạch hay thiếu người): coi như máy chưa nhận gì.
        Some(known) if db_version(record.resync_seq) > known => {
            forget_everything_pushed(tx, terminal)?;
            queue_missing_parties(tx, terminal, now_ms)?;
            log::info!("đồng bộ: server yêu cầu đẩy lại toàn bộ người xuống máy {terminal}");
        }
        Some(_) => {}
    }
    Ok(ChangeOutcome::Applied)
}

/// Thêm dòng đồng bộ cho mọi người chưa có dòng trên máy này.
fn queue_missing_parties(
    tx: &Transaction<'_>,
    terminal: &str,
    now_ms: i64,
) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO terminal_sync (terminal_id, kind, ref_id, desired_version, pushed_version, state, attempts, next_attempt_at, updated_at, pushed_fingerprint)
         SELECT ?1, 'party', id, 1, 0, 'pending', 0, 0, ?2, NULL FROM party WHERE 1
         ON CONFLICT DO NOTHING",
        params![terminal, now_ms],
    )?;
    Ok(())
}

/// Đưa mọi dòng của máy về `pending` và bỏ dấu vân tay đã đẩy, nên lần đẩy sau gửi lại đủ chuỗi lệnh của từng người.
fn forget_everything_pushed(tx: &Transaction<'_>, terminal: &str) -> rusqlite::Result<()> {
    tx.execute(
        "UPDATE terminal_sync
         SET state = 'pending', pushed_fingerprint = NULL, pushed_version = 0,
             attempts = 0, next_attempt_at = 0, last_error = NULL
         WHERE terminal_id = ?1 AND kind = 'party'",
        params![terminal],
    )?;
    Ok(())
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
            mark_party_pending(tx, id, now_ms)?;
            // Thẻ, mặt của người đó cũng thu hồi (người ngưng thì máy xóa cả người lẫn thẻ, mặt; dòng đồng bộ của người đã đặt lại ở trên).
            let credentials: Vec<(i64, i64)> = tx
                .prepare(
                    "SELECT id, version FROM credential WHERE party_id = ?1 AND status = 'active'",
                )?
                .query_map(params![id], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            for (credential, credential_version) in credentials {
                let next = credential_version.saturating_add(1);
                tx.execute("UPDATE credential SET status = 'revoked', revoked_at = ?2, version = ?3 WHERE id = ?1", params![credential, now_s, next])?;
            }
            Ok(ChangeOutcome::Applied)
        }
        GoneKind::Credential => {
            let row: Option<(i64, i64, String, String, i64)> = tx
                .query_row(
                    "SELECT id, version, status, method, party_id FROM credential WHERE cloud_id = ?1",
                    params![cloud_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .optional()?;
            let Some((id, version, status, method, party)) = row else {
                return Ok(ChangeOutcome::Skipped);
            };
            if status == "revoked" {
                return Ok(ChangeOutcome::Skipped);
            }
            let next = version.saturating_add(1);
            tx.execute("UPDATE credential SET status = 'revoked', revoked_at = ?2, version = ?3 WHERE id = ?1", params![id, now_s, next])?;
            if method != "fingerprint" {
                mark_party_pending(tx, party, now_ms)?;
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

/// Đặt dòng đồng bộ của NGƯỜI này về `pending` cho MỌI máy chấm công hiện có.
///
/// Gọi mỗi khi thứ máy cần biết về người đó đổi (hồ sơ, thẻ, mặt). `desired_version` là "thế hệ" của dòng: tăng 1 mỗi lần đổi và không bao giờ
/// lùi (`mark_synced` đưa lại thế hệ đã đọc để biết người có đổi tiếp trong lúc đẩy không). Dòng `synced`, `failed` hay `dead` đều quay về
/// `pending` với bộ đếm lỗi làm lại từ 0; dấu vân tay đã đẩy giữ nguyên để chu kỳ đẩy còn so được.
fn mark_party_pending(tx: &Transaction<'_>, party: i64, now_ms: i64) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO terminal_sync (terminal_id, kind, ref_id, desired_version, pushed_version, state, attempts, next_attempt_at, updated_at, pushed_fingerprint)
         SELECT id, 'party', ?1, 1, 0, 'pending', 0, 0, ?2, NULL FROM terminal WHERE 1
         ON CONFLICT (terminal_id, kind, ref_id) DO UPDATE SET
             desired_version = terminal_sync.desired_version + 1,
             state = 'pending', attempts = 0, next_attempt_at = 0, last_error = NULL, updated_at = excluded.updated_at",
        params![party, now_ms],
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
        "SELECT id, pump_id, host, port, https, username, password, cloud_id, version, resync_seq FROM terminal ORDER BY id",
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
            resync_seq: row.get::<_, i64>(9).map(version_from_db)?,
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

fn sync_not_found(key: &SyncKey) -> PortError {
    PortError::not_found(format!("không có dòng đồng bộ {key:?}"))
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
