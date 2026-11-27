//! Chạy file `migrations/*.sql` theo thứ tự, ghi phiên bản đã áp.
//!
//! Phiên bản đã áp nằm trong `PRAGMA user_version` của SQLite. Mỗi migration chạy trong một giao dịch cùng việc nâng `user_version`:
//! hoặc áp xong cả file, hoặc không áp gì. Chạy lại trên DB đã áp thì không làm gì.

use rusqlite::Connection;

/// Danh sách migration theo thứ tự: (phiên bản, nội dung SQL). Thêm migration mới ở cuối, không sửa cái đã có.
const MIGRATIONS: &[(u32, &str)] = &[
    (1, include_str!("../migrations/0001_init.sql")),
    (2, include_str!("../migrations/0002_face_image.sql")),
    (3, include_str!("../migrations/0003_party_allowed_here.sql")),
    (4, include_str!("../migrations/0004_sensor_identity.sql")),
    (
        5,
        include_str!("../migrations/0005_drop_party_allowed_here.sql"),
    ),
    (6, include_str!("../migrations/0006_sync_by_person.sql")),
    (7, include_str!("../migrations/0007_terminal_resync.sql")),
];

/// Áp mọi migration chưa áp.
pub(crate) fn apply(connection: &mut Connection) -> rusqlite::Result<()> {
    let current: u32 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    for (version, sql) in MIGRATIONS {
        if *version <= current {
            continue;
        }
        let transaction = connection.transaction()?;
        transaction.execute_batch(sql)?;
        // PRAGMA không nhận tham số ràng buộc; `version` là hằng của ta, không phải dữ liệu ngoài.
        transaction.execute_batch(&format!("PRAGMA user_version = {version}"))?;
        transaction.commit()?;
    }
    Ok(())
}
