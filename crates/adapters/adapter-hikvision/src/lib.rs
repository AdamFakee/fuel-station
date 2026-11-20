//! `adapter-hikvision`: Nói chuyện ISAPI với máy chấm công Hikvision: nhận event, phát âm thanh, quản trị người/thẻ/mặt.
//!
//! # Input
//! - Cấu hình máy chấm công (từ server): IP, cổng, https, tên đăng nhập, mật khẩu.
//! - Event thô từ `alertStream` (JSON, multipart) và truy vấn bù `AcsEvent`.
//! - `Notice` cần phát (từ port `Announcer`).
//! - `TerminalOp` (từ port `TerminalAdmin`).
//!
//! # Output
//! - `Credential { cách, mã số, thời điểm, event serial }` cho `IdentitySource`.
//! - Luồng âm thanh G.711 µ-law 8 kHz xuống loa (TwoWayAudio).
//! - Kết quả từng lệnh ISAPI dạng `PortResult`.
//!
//! # Không làm
//! - Gán vai trò tài xế hay xe (không biết, việc của `Directory`).
//! - Quyết định ghép hay mở khóa.
//! - Gọi adapter khác.
//!
//! Chi tiết ở `README.md` cùng thư mục.

mod alert_stream;
mod announcer;
mod digest;
mod event_mapper;
mod g711;
mod http;
mod pacing;
mod terminal_admin;

pub use alert_stream::HikvisionIdentitySource;
pub use announcer::{BeepAudio, HikvisionAnnouncer, PromptAudio};
pub use http::{
    Body, Http, HttpMethod, HttpRequest, HttpResponse, StreamOpener, TerminalEndpoint, UreqHttp,
};
pub use pacing::{PacedReader, RealTicker, Ticker};
pub use terminal_admin::{HikvisionTerminalAdmin, ImageFetcher, UreqImageFetcher};

#[cfg(test)]
mod tests;
