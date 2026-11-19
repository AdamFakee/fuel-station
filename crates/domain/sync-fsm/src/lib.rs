//! `sync-fsm`: Máy trạng thái một chu kỳ đồng bộ danh mục (kéo từ cloud, đẩy xuống máy chấm công) cùng chính sách thử lại.
//!
//! # Input
//! - `Event::Tick`.
//! - `Event::Pulled(changes)`.
//! - `Event::Planned(ops)`.
//! - `Event::Applied`.
//! - `Event::ApplyFailed`.
//!
//! # Output
//! - Trạng thái: `Idle`, `Pulling`, `Pushing`, `Synced`, `Failed`.
//! - `Vec<Effect>`: `Pull(since)`, `Apply(ops)`, `ScheduleRetry(delay)`, `Record`.
//!
//! # Không làm
//! - Gọi cloud hay máy chấm công.
//! - Đọc đồng hồ.
//! - Quyết định nội dung lệnh (việc của `sync-planner`).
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
