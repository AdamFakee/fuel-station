//! Cài `Directory` (chỉ đọc) bằng SQLite: tra credential ra người hoặc xe.
//!
//! - Không có credential: `Ok(None)`.
//! - Credential đã thu hồi **vẫn trả về** (kèm trạng thái `Revoked`) để `access-policy` từ chối đúng lý do, trừ khi cùng mã số đã được
//!   cấp lại cho credential đang hiệu lực: khi đó trả credential đang hiệu lực.
//! - Thời gian trong DB là epoch **giây**; `Person` dùng mili giây nên nhân 1000 ở đây.

use rusqlite::params;
use station_core::{
    Credential, CredentialId, PartyId, Person, PortError, PortResult, Resolved, TimeMs,
};
use station_ports::directory::Directory;

use crate::SqliteStore;
use crate::convert::{
    credential_status_from_text, method_from_text, method_text, party_kind_from_text,
    party_status_from_text,
};

/// Truy vấn: ưu tiên credential đang hiệu lực, rồi tới credential mới nhất.
const RESOLVE_SQL: &str = "
    SELECT p.id, p.kind, p.code, p.name, p.status, p.valid_from, p.valid_to, p.allowed_here,
           c.id, c.method, c.status
    FROM credential c
    JOIN party p ON p.id = c.party_id
    WHERE c.method = ?1 AND c.external_id = ?2
    ORDER BY (c.status = 'active') DESC, c.id DESC
    LIMIT 1";

/// Hàng đọc thẳng từ DB, chưa đổi kiểu.
struct RawRow {
    party_id: i64,
    kind: String,
    code: String,
    name: String,
    status: String,
    valid_from: Option<i64>,
    valid_to: Option<i64>,
    allowed_here: bool,
    credential_id: i64,
    method: String,
    credential_status: String,
}

impl Directory for SqliteStore {
    fn resolve(&self, credential: &Credential) -> PortResult<Option<Resolved>> {
        let raw = self.with_connection(|connection| {
            let mut statement = connection.prepare_cached(RESOLVE_SQL)?;
            let mut rows = statement.query(params![
                method_text(credential.method),
                credential.external_id
            ])?;
            let Some(row) = rows.next()? else {
                return Ok(None);
            };
            Ok(Some(RawRow {
                party_id: row.get(0)?,
                kind: row.get(1)?,
                code: row.get(2)?,
                name: row.get(3)?,
                status: row.get(4)?,
                valid_from: row.get(5)?,
                valid_to: row.get(6)?,
                allowed_here: row.get(7)?,
                credential_id: row.get(8)?,
                method: row.get(9)?,
                credential_status: row.get(10)?,
            }))
        })?;
        raw.map(into_resolved).transpose()
    }
}

fn into_resolved(raw: RawRow) -> PortResult<Resolved> {
    Ok(Resolved {
        person: Person {
            id: PartyId(raw.party_id),
            kind: party_kind_from_text(&raw.kind)?,
            code: raw.code,
            name: raw.name,
            status: party_status_from_text(&raw.status)?,
            valid_from: seconds_to_time(raw.valid_from)?,
            valid_to: seconds_to_time(raw.valid_to)?,
            allowed_here: raw.allowed_here,
        },
        credential_id: CredentialId(raw.credential_id),
        method: method_from_text(&raw.method)?,
        credential_status: credential_status_from_text(&raw.credential_status)?,
    })
}
/// Epoch giây trong DB sang `TimeMs` (mili giây). Số âm là dữ liệu hỏng.
fn seconds_to_time(seconds: Option<i64>) -> PortResult<Option<TimeMs>> {
    seconds
        .map(|value| {
            u64::try_from(value)
                .map(|secs| TimeMs(secs.saturating_mul(1000)))
                .map_err(|_| PortError::invalid_data(format!("thời gian âm trong DB: {value}")))
        })
        .transpose()
}
