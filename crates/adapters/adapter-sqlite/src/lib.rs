//! `adapter-sqlite`: Cài các port lưu trữ bằng SQLite: Directory, SalesStore, AuditLog, OutboxQueue, PartyRepo.
//!
//! # Input
//! - Lời gọi từ các port: `resolve`, `save(sale)`, `append(audit)`, `fetch_due`, `apply(changes)`...
//!
//! # Output
//! - `Person`, `Unknown`, danh sách bản ghi chờ đẩy, hoặc `PortResult` ok/lỗi.
//!
//! # Không làm
//! - Chứa luật nghiệp vụ (luật ở `access-policy`).
//! - Gọi adapter khác.
//! - Quyết định khi nào ghi (việc của `edge-service`).
//!
//! Chi tiết ở `README.md` cùng thư mục.

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use rusqlite::Connection;
use station_core::PortResult;

use crate::error::{db_error, poisoned};

mod audit_log;
mod convert;
mod directory;
mod error;
mod migrations;
mod outbox_queue;
mod party_repo;
mod sales_store;

/// Kho dữ liệu cục bộ bằng SQLite. Một đối tượng này cài đặt mọi port lưu trữ (mỗi port ở một module).
///
/// Giữ **một** kết nối sau `Mutex`: mọi truy cập được tuần tự hóa, đủ cho vài trụ bơm, và đơn giản. `Send + Sync` để dùng chung giữa các task.
pub struct SqliteStore {
    connection: Mutex<Connection>,
}

impl SqliteStore {
    /// Mở (hoặc tạo) file DB rồi áp migration.
    ///
    /// # Errors
    /// `PortError` nếu không mở được file hoặc migration lỗi.
    pub fn open(path: &Path) -> PortResult<Self> {
        Self::from_connection(Connection::open(path).map_err(db_error)?)
    }

    /// DB trong bộ nhớ (mất khi đóng), dùng cho test.
    ///
    /// # Errors
    /// `PortError` nếu migration lỗi.
    pub fn open_in_memory() -> PortResult<Self> {
        Self::from_connection(Connection::open_in_memory().map_err(db_error)?)
    }

    fn from_connection(mut connection: Connection) -> PortResult<Self> {
        // Bật kiểm tra khóa ngoại (SQLite mặc định tắt) và WAL để đọc không chặn ghi.
        connection
            .execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;")
            .map_err(db_error)?;
        migrations::apply(&mut connection).map_err(db_error)?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    /// Chạy `work` với kết nối, đổi lỗi SQLite sang `PortError`.
    fn with_connection<T>(
        &self,
        work: impl FnOnce(&Connection) -> rusqlite::Result<T>,
    ) -> PortResult<T> {
        let guard: MutexGuard<'_, Connection> = self.connection.lock().map_err(|_| poisoned())?;
        work(&guard).map_err(db_error)
    }
}

#[cfg(test)]
mod tests;
