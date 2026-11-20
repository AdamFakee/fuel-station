//! `CloudSink`: gửi một envelope đi (cloud).
//!
//! Cách phân loại lỗi quyết định relay làm gì tiếp (lõi đọc `ErrorKind`, không đọc chuỗi lỗi):
//! - `Timeout`, `Unavailable`: tạm thời, **thử lại** (lùi lịch).
//! - `Rejected`: cloud từ chối hẳn (định dạng sai...), thử lại y nguyên vẫn bị từ chối: đánh dấu `dead`, không thử mãi.
//! - Thành công cũng gồm trường hợp cloud báo "đã nhận trước đó" (trùng `id`): coi như xong.

use station_core::{PortResult, TimeMs};

/// Gói gửi đi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    /// Khóa chống trùng (cũng là `idempotency_key` của dòng outbox).
    pub id: String,
    /// Chủ đề, ví dụ `sale.completed`.
    pub topic: String,
    /// Phiên bản định dạng payload, để phía nhận xử lý khi ta đổi định dạng.
    pub version: u32,
    /// Lúc sự việc xảy ra (đồng hồ của ta).
    pub occurred_at: TimeMs,
    /// Nội dung (JSON).
    pub payload: String,
}

/// Nơi nhận dữ liệu đi.
pub trait CloudSink: Send + Sync {
    /// Gửi một envelope. Gửi lại cùng `id` không hại (phía nhận loại trùng).
    ///
    /// # Errors
    /// Xem phân loại lỗi ở đầu module.
    fn publish(&self, envelope: &Envelope) -> PortResult<()>;
}

#[cfg(test)]
mod tests;
