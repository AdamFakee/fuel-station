//! Đổi lỗi của SQLite sang `PortError`: lõi chỉ nhìn `ErrorKind`, không biết `rusqlite`.

use rusqlite::ErrorCode;
use station_core::{ErrorKind, PortError};

/// Đổi lỗi `rusqlite` sang `PortError`, giữ lỗi gốc để ghi log.
///
/// - Vi phạm ràng buộc hoặc trigger (`RAISE(ABORT)`): `Conflict` (thử lại y nguyên vẫn hỏng).
/// - DB đang bị khóa hoặc bận: `Unavailable` (thử lại được).
/// - Còn lại: `Internal`.
pub(crate) fn db_error(error: rusqlite::Error) -> PortError {
    let kind = match error.sqlite_error_code() {
        Some(ErrorCode::ConstraintViolation) => ErrorKind::Conflict,
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => ErrorKind::Unavailable,
        Some(_) | None => ErrorKind::Internal,
    };
    PortError::new(kind, format!("lỗi SQLite: {error}")).with_source(error)
}

/// Mutex của kết nối bị hỏng (một luồng đã panic khi đang giữ).
pub(crate) fn poisoned() -> PortError {
    PortError::internal("kết nối SQLite không dùng được (mutex bị hỏng)")
}

/// Giá trị trong DB không thuộc tập đã biết (dữ liệu hỏng hoặc migration lệch với code).
pub(crate) fn unknown_value(column: &str, value: &str) -> PortError {
    PortError::invalid_data(format!("cột {column} có giá trị lạ: {value:?}"))
}
