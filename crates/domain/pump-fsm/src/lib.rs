//! `pump-fsm`: Máy trạng thái một cột bơm: khóa, mở, chờ bóp cò, bơm, khóa lại. Luôn ưu tiên khóa.
//!
//! # Input
//! - `Event::Authorized`.
//! - `Event::Reply` (ACK, trạng thái bộ số đã giải mã).
//! - `Event::CommandRejected`.
//! - `Event::Tick` (mốc thời gian).
//! - `Event::Cancel`, `Event::Retry`.
//!
//! # Output
//! - Trạng thái: `LOCKED`, `ENABLING`, `READY`, `PUMPING`, `LOCKING`, `FAULTED`.
//! - `Vec<Effect>`: `Send(lệnh)`, `Announce(Ready | Idle | Timeout | Error)`, `Record(giao dịch)`, `Alert`.
//!
//! # Không làm
//! - Gọi serial, đọc đồng hồ, sleep.
//! - Lưu trạng thái xuống DB (khởi động lại luôn khóa, nên không cần).
//! - Biết người dùng là ai (việc của luồng xác thực).
//!
//! Chi tiết ở `README.md` cùng thư mục.

#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]
// FSM: match phải liệt kê hết các trạng thái và sự kiện, không dùng `_ =>`, để thêm biến thể mới thì trình biên dịch báo chỗ cần sửa.
#![warn(
    clippy::wildcard_enum_match_arm,
    clippy::match_wildcard_for_single_variants
)]

#[cfg(test)]
mod tests;
