//! `access-policy`: Luật hợp lệ: nhận kết quả tra cứu một người và quyết định chấp nhận hay từ chối.
//!
//! # Input
//! - Kết quả tra cứu từ `Directory`: `Person` hoặc `Unknown` hoặc lỗi.
//! - `Credential` đã nhận (cách xác thực, mã số).
//! - Mốc thời gian hiện tại.
//!
//! # Output
//! - `Verdict::Accept(Person)`.
//! - `Verdict::Reject(reason)`: `Unknown`, `Blocked`, `Expired`, `NotYetValid`, `DirectoryError`.
//!
//! # Không làm
//! - Tra cứu dữ liệu (việc của `Directory`).
//! - Đọc đồng hồ (thời gian là tham số).
//! - Có luật hạn mức (lượng xăng không giới hạn).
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
