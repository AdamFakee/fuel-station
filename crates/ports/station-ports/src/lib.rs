//! `station-ports`: Các hợp đồng (trait) giữa lõi và thế giới ngoài. Chỉ khai báo, không có cài đặt.
//!
//! # Input
//! - Không có.
//!
//! # Output
//! - 12 port, mỗi port một module: xem bảng bên dưới.
//!
//! # Không làm
//! - Có cài đặt (đó là việc của adapter).
//! - Phụ thuộc adapter hay FSM.
//! - Quyết định kiểu bất đồng bộ (xem câu hỏi mở).
//!
//! Chi tiết ở `README.md` cùng thư mục.

#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]

pub mod announcer;
pub mod audit_log;
pub mod clock;
pub mod cloud_sink;
pub mod directory;
pub mod identity_source;
pub mod master_data_source;
pub mod outbox_queue;
pub mod party_repo;
pub mod pump_driver;
pub mod sales_store;
pub mod terminal_admin;
