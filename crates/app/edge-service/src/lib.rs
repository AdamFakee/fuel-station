//! `edge-service`: Chương trình chạy trên mini server: nối adapter vào port, điều phối các FSM, chạy các task nền.
//!
//! # Input
//! - Cấu hình cục bộ TỐI THIỂU: địa chỉ server, mã trạm, token, thư mục dữ liệu. (Trụ, cảm biến, cổng COM, máy chấm công đều LẤY TỪ SERVER.)
//! - `Credential` từ `IdentitySource` (mỗi trụ một luồng, theo máy chấm công của trụ).
//! - `Reply`, `Status` từ `PumpDriver`.
//! - Tick từ `Clock`.
//! - Thay đổi danh mục từ `MasterDataSource`.
//!
//! # Output
//! - Event đưa vào các FSM; thực thi Effect: gửi lệnh, phát thông báo, lưu giao dịch, ghi log, đẩy outbox.
//! - Log có cấu trúc.
//!
//! # Không làm
//! - Chứa luật nghiệp vụ (luật nằm ở FSM và `access-policy`).
//! - Để một task hỏng làm sập vòng điều khiển cột bơm.
//!
//! Chi tiết ở `README.md` cùng thư mục.

mod config;
mod identity_task;
mod outbox_relay;
mod pump_task;
mod sync_task;
mod system_clock;
mod topology_task;
mod wiring;

// Kênh quan sát cho tools/dev-console. Chỉ biên dịch khi bật feature `debug` (xem Cargo.toml).
#[cfg(feature = "debug")]
mod debug_bus;
