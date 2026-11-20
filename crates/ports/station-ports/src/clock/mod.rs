//! `Clock`: `now() -> TimeMs`. Lõi không gọi `Instant::now` hay `SystemTime::now` (clippy cấm ở tầng domain).
//!
//! Mọi mốc thời gian trong hệ thống đều lấy từ **một** đồng hồ này (đồng hồ của ta), không dùng giờ ghi trên sự kiện của máy chấm công.
//! Test dùng bản giả để điều khiển thời gian từng bước, không `sleep`.

use station_core::TimeMs;

/// Đồng hồ của hệ thống.
pub trait Clock: Send + Sync {
    /// Thời điểm hiện tại, mili giây từ 1970.
    fn now(&self) -> TimeMs;
}

#[cfg(test)]
mod tests;
