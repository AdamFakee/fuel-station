//! `sync-planner`: Hàm thuần: từ các bản ghi cần đẩy, sinh danh sách lệnh xuống máy chấm công theo đúng thứ tự.
//!
//! # Input
//! - Danh sách bản ghi cần đẩy: loại (người, thẻ, mặt), phiên bản mong muốn, phiên bản đã đẩy, hành động (upsert hoặc xóa).
//! - Danh sách máy chấm công cần đẩy tới (mọi bản ghi đều đẩy xuống mọi máy, vì tài xế và xe không gắn với trụ).
//!
//! # Output
//! - `Vec<TerminalOp>` theo thứ tự: thêm người, rồi thẻ, rồi mặt; xóa thì ngược lại.
//!
//! # Không làm
//! - Gọi máy chấm công.
//! - Đọc DB.
//! - Giữ trạng thái giữa các lần gọi.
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
