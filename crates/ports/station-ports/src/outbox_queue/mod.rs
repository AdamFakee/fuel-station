//! `OutboxQueue`: lấy các dòng outbox đến hạn, đánh dấu đã gửi hoặc lỗi.
//!
//! Outbox đảm bảo dữ liệu nghiệp vụ không mất khi gửi đi nơi khác (cloud) mà vẫn không làm hỏng việc bơm khi mất mạng
//! (`docs/07-local-data.md` mục 5). Dòng được ghi bởi `SalesStore` cùng giao dịch với dữ liệu nghiệp vụ; port này chỉ lo phần **đọc và
//! đánh dấu** cho task relay.
//!
//! Gửi ít nhất một lần (at-least-once): có thể gửi trùng, phía nhận dùng `idempotency_key` để loại.

use station_core::{PortResult, TimeMs};

/// Mã dòng outbox. Tăng dần theo thứ tự ghi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OutboxId(pub i64);

/// Một dòng outbox đang chờ gửi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxRow {
    /// Mã dòng.
    pub id: OutboxId,
    /// Khóa chống trùng, ví dụ `sale:3:49` (trụ 3, lần bơm thứ 49).
    pub idempotency_key: String,
    /// Chủ đề, ví dụ `sale.completed`.
    pub topic: String,
    /// Nội dung (JSON).
    pub payload: String,
    /// Lúc ghi.
    pub created_at: TimeMs,
    /// Số lần đã thử gửi.
    pub attempts: u32,
}

/// Việc làm tiếp sau một lần gửi lỗi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// Thử lại từ thời điểm này (lùi lịch).
    RetryAt(TimeMs),
    /// Quá số lần: đánh dấu `dead` (cảnh báo, giữ lại, không tự xóa).
    GiveUp,
}

/// Hàng đợi outbox.
pub trait OutboxQueue: Send + Sync {
    /// Lấy tối đa `limit` dòng `pending` đã đến hạn (`next_attempt_at <= now`), theo thứ tự `id` tăng dần.
    ///
    /// Dòng đang bị lùi lịch không chặn các dòng sau.
    ///
    /// # Errors
    /// `PortError` khi không đọc được.
    fn due(&self, now: TimeMs, limit: usize) -> PortResult<Vec<OutboxRow>>;

    /// Đánh dấu đã gửi thành công (trạng thái cuối, không đổi lại được).
    ///
    /// # Errors
    /// `NotFound` nếu không có dòng.
    fn mark_sent(&self, id: OutboxId, at: TimeMs) -> PortResult<()>;

    /// Ghi nhận một lần gửi lỗi: tăng số lần thử, lưu thông báo lỗi, rồi hoặc hẹn thử lại hoặc bỏ cuộc theo `failure`.
    ///
    /// # Errors
    /// `NotFound` nếu không có dòng; `Conflict` nếu dòng đã gửi rồi.
    fn mark_failed(
        &self,
        id: OutboxId,
        error: &str,
        failure: Failure,
        at: TimeMs,
    ) -> PortResult<()>;

    /// Người vận hành gửi lại một dòng `dead`: đưa về `pending`, đến hạn ngay.
    ///
    /// # Errors
    /// `NotFound` nếu không có dòng; `Conflict` nếu dòng không ở trạng thái `dead`.
    fn requeue_dead(&self, id: OutboxId, at: TimeMs) -> PortResult<()>;
}

#[cfg(test)]
mod tests;
