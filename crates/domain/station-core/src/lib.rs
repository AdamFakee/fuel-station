//! `station-core`: Kiểu dữ liệu dùng chung và nền tảng lỗi: định danh, đơn vị, Credential, Person, lỗi chung.
//!
//! # Input
//! - Không có: crate này chỉ khai báo kiểu, không nhận dữ liệu từ đâu cả.
//!
//! # Output
//! - `ErrorKind`, `PortError`, `PortResult<T>`: lỗi chung của mọi port.
//! - Đơn vị: `Ml` (mililít), `TimeMs` (mốc thời gian), `DurationMs` (khoảng thời gian).
//! - Định danh: `PumpId` (trụ), `SensorSerial` (serial cảm biến/bộ số), `TerminalId`, `PartyId`, `CredentialId`, `SessionId`.
//! - Đối tượng và xác thực: `PartyKind`, `Method`, `PartyStatus`, `CredentialStatus`, `Person`, `Resolved` (kết quả tra cứu), `IdentifiedParty`, `RejectReason`.
//! - Đồng bộ xuống máy chấm công: `TerminalPerson`, `TerminalFace` (trạng thái mong muốn của một người trên máy).
//!
//! # Không làm
//! - Có logic nghiệp vụ hay máy trạng thái.
//! - Làm I/O hoặc đọc đồng hồ.
//! - Phụ thuộc crate nào khác trong workspace.
//!
//! Chi tiết ở `README.md` cùng thư mục.

#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]
// FSM: match phải liệt kê hết các trạng thái và sự kiện, không dùng `_ =>`, để thêm biến thể mới thì trình biên dịch báo chỗ cần sửa.
#![warn(
    clippy::wildcard_enum_match_arm,
    clippy::match_wildcard_for_single_variants
)]

mod error;
mod ids;
mod party;
mod secret;
mod terminal_person;
mod units;

pub use error::{ErrorKind, PortError, PortResult};
pub use ids::{CredentialId, PartyId, PumpId, SensorSerial, SessionId, TerminalId};
pub use party::{
    Credential, CredentialStatus, IdentifiedParty, Method, PartyKind, PartyStatus, Person,
    RejectReason, Resolved,
};
pub use secret::Secret;
pub use terminal_person::{TerminalFace, TerminalPerson};
pub use units::{DurationMs, Ml, TimeMs};

#[cfg(test)]
mod tests;
