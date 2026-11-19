//! `pairing-fsm`: Máy trạng thái ghép một tài xế và một xe trong cửa sổ thời gian (mặc định 60 giây). Mỗi trụ một bản.
//!
//! # Input
//! - `Event::Identified` (người đã được xác minh, kèm `kind`, thời điểm).
//! - `Event::Rejected` (lý do từ chối).
//! - `Event::Tick` (mốc thời gian hiện tại).
//! - `Event::Reset`.
//!
//! # Output
//! - Trạng thái mới: `Idle`, `HaveDriver`, `HaveVehicle`, `Paired`, `Expired`.
//! - `Vec<Effect>`: `Authorize(driver, vehicle)`, `Announce(Rejected)`, ghi log.
//!
//! # Không làm
//! - Gọi I/O, đọc đồng hồ, sleep.
//! - Tự tra cứu người (việc của port `Directory`).
//! - Biết cột bơm hay máy chấm công.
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
