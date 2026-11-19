//! `topology-planner`: Hàm thuần: kiểm tra cấu hình trạm từ server (trụ, cảm biến, máy chấm công) và so khớp với các trụ đang chạy để biết cần bật, dừng hay nối lại gì.
//!
//! # Input
//! - Cấu hình trạm mong muốn (từ DB): danh sách trụ, mỗi trụ có một cảm biến (serial, cổng COM, baud) và một máy chấm công (IP, cổng, tài khoản).
//! - Trạng thái đang chạy: trụ nào đang có task, trụ đó đã KHÓA hay đang bơm/có phiên đang chờ.
//!
//! # Output
//! - `validate`: `Ok` hoặc danh sách lỗi (từ chối cả bản, không áp nửa vời).
//! - `plan`: `Vec<TopologyAction>`: `StartPump`, `StopPump`, `RestartSensorLink`, `ReconnectTerminal`, `PushFullCatalog(terminal)`.
//!
//! # Không làm
//! - Mở cổng COM hay kết nối máy chấm công (việc của `edge-service`).
//! - Đọc DB hay đồng hồ.
//! - Dừng một trụ đang bơm: chỉ dừng khi đã khóa.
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
