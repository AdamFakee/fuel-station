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
//! - Log có cấu trúc (qua crate `log`).
//!
//! # Không làm
//! - Chứa luật nghiệp vụ (luật nằm ở FSM và `access-policy`).
//! - Để một task hỏng làm sập vòng điều khiển cột bơm.
//!
//! # Bản đồ
//! | Module | Việc |
//! |---|---|
//! | [`wiring`] | `Ports`, `DeviceFactory` và `EdgeService` (vòng điều phối). Nơi ghép mọi thứ. |
//! | [`pump_controller`] | Điều khiển MỘT trụ: danh tính, ghép cặp, mở khóa, bơm, ghi giao dịch. |
//! | [`pump_task`] | `PumpWorker` và thread của một trụ. |
//! | [`topology_task`] | `Supervisor`: so khớp cấu hình trạm với các trụ đang chạy. |
//! | [`sync_task`] | `SyncRunner`: kéo danh mục từ server, đẩy xuống máy chấm công. |
//! | [`retire_task`] | `PumpRetirer`: trụ đã ngừng thì dọn máy chấm công rồi xóa cấu hình ở trạm. |
//! | [`outbox_relay`] | Đẩy outbox lên cloud. |
//! | [`real_devices`] | `DeviceFactory` bằng cổng COM và ISAPI thật. |
//! | [`config`], [`system_clock`] | Cấu hình tối thiểu, đồng hồ thật. |
//!
//! Chi tiết ở `README.md` cùng thư mục.

pub mod config;
mod mapping;
pub mod outbox_relay;
pub mod pump_controller;
pub mod pump_task;
pub mod real_devices;
pub mod retire_task;
pub mod sync_task;
pub mod system_clock;
pub mod topology_task;
pub mod wiring;

// Kênh quan sát cho tools/dev-console. Chỉ biên dịch khi bật feature `debug` (xem Cargo.toml).
#[cfg(feature = "debug")]
mod debug_bus;
