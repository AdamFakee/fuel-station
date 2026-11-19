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

mod audit_log;
mod directory;
mod migrations;
mod outbox_queue;
mod party_repo;
mod sales_store;

#[cfg(test)]
mod tests;
