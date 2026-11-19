//! `montech-codec`: Đổi qua lại giữa byte và lệnh/phản hồi Montech RS-485. Thuần, không I/O.
//!
//! # Input
//! - `&[u8]`: khung thô nhận từ đường truyền.
//! - Struct lệnh + serial trụ + epoch (do người gọi cung cấp, crate không đọc đồng hồ).
//!
//! # Output
//! - `Vec<u8>`: khung `0x7E | Length | Cmd | Data | CRC | 0x7F`.
//! - Phản hồi đã giải mã (ACK, trạng thái) hoặc `FrameError`.
//!
//! # Không làm
//! - Mở cổng serial hay đọc đồng hồ.
//! - Biết "khi nào nên mở khóa".
//! - Phụ thuộc `station-core` (đây là lớp dây, độc lập).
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
