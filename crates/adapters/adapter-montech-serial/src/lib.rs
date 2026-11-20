//! `adapter-montech-serial`: Gửi và nhận khung RS-485 với bộ số Montech qua cổng serial. Cài port `PumpDriver`.
//!
//! # Input
//! - `Command` có kiểu từ port `PumpDriver`: `RemoteOn`, `AllowOn`, `SetLimit`, `Read`.
//! - Cấu hình cảm biến (từ server): cổng COM (riêng cho mỗi trụ, cố định), baud, serial (dùng để đóng khung lệnh).
//!
//! # Output
//! - `Reply` có kiểu: `Ack`, `Status`.
//! - Lỗi có kiểu qua `PortError`: `Timeout`, `Rejected`, `InvalidData`.
//!
//! # Không làm
//! - Biết "khi nào nên mở khóa" (chỉ làm theo lệnh).
//! - Gọi adapter khác.
//! - Tự quyết thử lại (việc của lõi).
//!
//! Chi tiết ở `README.md` cùng thư mục.

mod driver;
mod echo;
mod transport;

pub use driver::{DEFAULT_REPLY_TIMEOUT, MontechPumpDriver};
pub use transport::{DEFAULT_BAUD, SerialTransport, Transport};

#[cfg(test)]
mod tests;
