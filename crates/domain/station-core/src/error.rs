//! Lỗi nền tảng dùng chung cho mọi port.
//!
//! Nguyên tắc: lõi quyết định thử lại hay không dựa vào [`ErrorKind`], KHÔNG đọc chuỗi lỗi.
//! Mỗi crate adapter có enum lỗi riêng (dùng `thiserror`) rồi đổi sang [`PortError`] ở ranh giới port.

use std::error::Error as StdError;

/// Phân loại lỗi theo cách lõi cần xử lý.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// Quá thời gian chờ phản hồi. Thử lại được.
    Timeout,
    /// Đích tạm thời không dùng được (mất mạng, thiết bị tắt). Thử lại được.
    Unavailable,
    /// Đích từ chối yêu cầu (lệnh sai, status khác 0). Thử lại y nguyên vẫn bị từ chối.
    Rejected,
    /// Đích từ chối tài khoản (sai hoặc bị khoá mật khẩu, HTTP 401 hoặc 403). Thử lại y nguyên vẫn vô ích và có thể làm
    /// khoá tài khoản trên thiết bị, nên người gọi phải dừng hẳn với đích đó thay vì thử từng bản ghi.
    Unauthorized,
    /// Dữ liệu nhận về sai định dạng (CRC sai, JSON hỏng).
    InvalidData,
    /// Không tìm thấy thứ được yêu cầu.
    NotFound,
    /// Xung đột trạng thái (phiên bản cũ, bước chuyển trạng thái không hợp lệ).
    Conflict,
    /// Lỗi không thuộc loại nào ở trên (lỗi lập trình hoặc môi trường).
    Internal,
}

impl ErrorKind {
    /// Có nên thử lại cùng yêu cầu không. Chỉ lỗi tạm thời mới thử lại.
    #[must_use]
    pub const fn is_retryable(self) -> bool {
        matches!(self, Self::Timeout | Self::Unavailable)
    }
}

/// Lỗi chung của mọi port: một loại lỗi (để lõi quyết định) cùng thông điệp (để người đọc log).
#[derive(Debug, thiserror::Error)]
#[error("{kind:?}: {message}")]
pub struct PortError {
    kind: ErrorKind,
    message: String,
    #[source]
    source: Option<Box<dyn StdError + Send + Sync + 'static>>,
}

impl PortError {
    /// Tạo lỗi với loại và thông điệp.
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            source: None,
        }
    }

    /// Gắn lỗi gốc (ví dụ lỗi của thư viện serial) để log được chuỗi nguyên nhân.
    #[must_use]
    pub fn with_source(mut self, source: impl StdError + Send + Sync + 'static) -> Self {
        self.source = Some(Box::new(source));
        self
    }

    /// Loại lỗi.
    #[must_use]
    pub const fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// Thông điệp cho người đọc log.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Có nên thử lại cùng yêu cầu không (theo [`ErrorKind::is_retryable`]).
    #[must_use]
    pub const fn is_retryable(&self) -> bool {
        self.kind.is_retryable()
    }

    /// Lỗi quá thời gian chờ.
    pub fn timeout(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Timeout, message)
    }

    /// Lỗi đích không dùng được.
    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Unavailable, message)
    }

    /// Lỗi đích từ chối.
    pub fn rejected(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Rejected, message)
    }

    /// Lỗi đích từ chối tài khoản.
    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Unauthorized, message)
    }

    /// Lỗi dữ liệu sai định dạng.
    pub fn invalid_data(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::InvalidData, message)
    }

    /// Lỗi không tìm thấy.
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::NotFound, message)
    }

    /// Lỗi xung đột trạng thái.
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Conflict, message)
    }

    /// Lỗi nội bộ.
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Internal, message)
    }
}

/// Kết quả của mọi hàm trong port.
pub type PortResult<T> = Result<T, PortError>;
