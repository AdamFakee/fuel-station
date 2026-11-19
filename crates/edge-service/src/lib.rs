//! Service chạy trên Mini Server (edge): điều khiển cột bơm theo state machine.
//!
//! Ba lớp, mỗi lớp một file:
//! - `transport`: gửi/nhận byte (hiện chỉ có bản giả lập; sau này thêm bản cổng serial thật)
//! - `link`: nói chuyện với bộ số bằng lệnh có kiểu (dùng `montech-codec`)
//! - `controller`: vòng lặp chính, nối `pump-fsm` với `link`

pub mod controller;
pub mod link;
pub mod transport;

pub use controller::{Authorization, Controller, Output};
pub use link::{LinkError, PumpLink};
pub use transport::{SimTransport, Transport, TransportError};
