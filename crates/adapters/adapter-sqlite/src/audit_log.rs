//! Cài `AuditLog` bằng SQLite: chỉ thêm vào bảng `auth_log`.
//!
//! - **Chỉ thêm:** trigger `trg_auth_append_only` của DB chặn mọi `UPDATE`; adapter này cũng không có hàm sửa hay xóa.
//! - **Loại trùng:** chỉ mục duy nhất `ux_auth_terminal_event` (máy, số thứ tự sự kiện, chỉ cho dòng `credential`). Gặp trùng thì
//!   `ON CONFLICT DO NOTHING` bỏ qua và trả `Duplicate`; các lỗi ràng buộc khác (CHECK, khóa ngoại) vẫn là lỗi thật.
//! - Không lưu sinh trắc: `AuditEntry` vốn chỉ có mã số và kết quả.

use rusqlite::params;
use station_core::{PortResult, RejectReason};
use station_ports::audit_log::{AppendOutcome, AuditDecision, AuditEntry, AuditKind, AuditLog};

use crate::SqliteStore;
use crate::convert::{method_text, party_kind_text, time_to_db, u64_to_db};

const INSERT_SQL: &str = "
    INSERT INTO auth_log (at_ms, kind, pump_id, terminal_id, terminal_serial, terminal_time,
                          method, external_id, party_id, party_kind, party_name,
                          decision, reason, session_id, detail)
    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
    ON CONFLICT DO NOTHING";

impl AuditLog for SqliteStore {
    fn append(&self, entry: &AuditEntry) -> PortResult<AppendOutcome> {
        let at_ms = time_to_db(entry.at)?;
        let terminal_serial = match entry.terminal.as_ref().and_then(|stamp| stamp.serial) {
            Some(serial) => Some(u64_to_db(serial, "số thứ tự sự kiện")?),
            None => None,
        };
        let terminal_id = entry.terminal.as_ref().map(|stamp| stamp.terminal.as_str());
        let terminal_time = entry
            .terminal
            .as_ref()
            .and_then(|stamp| stamp.time.as_deref());
        let method = entry.credential.as_ref().map(|c| method_text(c.method));
        let external_id = entry.credential.as_ref().map(|c| c.external_id.as_str());
        let party = entry.party.as_ref();

        let inserted = self.with_connection(|connection| {
            connection.execute(
                INSERT_SQL,
                params![
                    at_ms,
                    kind_text(entry.kind),
                    entry.pump.map(|pump| pump.0),
                    terminal_id,
                    terminal_serial,
                    terminal_time,
                    method,
                    external_id,
                    party.map(|p| p.id.0),
                    party.map(|p| party_kind_text(p.kind)),
                    party.map(|p| p.name.as_str()),
                    entry.decision.map(decision_text),
                    entry.reason.map(reason_text),
                    entry.session.map(|session| session.0),
                    entry.detail.as_deref(),
                ],
            )
        })?;

        Ok(if inserted == 0 {
            AppendOutcome::Duplicate
        } else {
            AppendOutcome::Appended
        })
    }
}

const fn kind_text(kind: AuditKind) -> &'static str {
    match kind {
        AuditKind::Credential => "credential",
        AuditKind::PairFormed => "pair_formed",
        AuditKind::PairExpired => "pair_expired",
        AuditKind::UnlockRequested => "unlock_requested",
        AuditKind::UnlockOk => "unlock_ok",
        AuditKind::UnlockFailed => "unlock_failed",
    }
}

const fn decision_text(decision: AuditDecision) -> &'static str {
    match decision {
        AuditDecision::Accept => "accept",
        AuditDecision::Reject => "reject",
    }
}

const fn reason_text(reason: RejectReason) -> &'static str {
    match reason {
        RejectReason::Unknown => "Unknown",
        RejectReason::Blocked => "Blocked",
        RejectReason::Expired => "Expired",
        RejectReason::NotYetValid => "NotYetValid",
        RejectReason::WrongKind => "WrongKind",
        RejectReason::DirectoryError => "DirectoryError",
        RejectReason::NotAllowedHere => "NotAllowedHere",
    }
}
