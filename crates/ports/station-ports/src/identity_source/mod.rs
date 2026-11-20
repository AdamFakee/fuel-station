//! `IdentitySource`: luồng `Credential` (cách xác thực + mã số). KHÔNG báo vai trò.
//!
//! Nguồn là máy chấm công (sự kiện `alertStream`), nhưng lõi chỉ thấy "có một credential vừa được xuất trình". Máy chấm công **không** biết
//! đó là tài xế hay xe: vai trò do `Directory` tra ra.
//!
//! Mô hình kéo (pull): người gọi hỏi "có gì mới không, chờ tối đa bao lâu". Adapter lo chuyện nối lại, lọc trùng và bù sự kiện
//! bị lỡ; lõi chỉ nhận sự kiện theo thứ tự.

use station_core::{Credential, DurationMs, PortResult, TerminalId, TimeMs};

/// Một lần xác thực mà máy chấm công báo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentityEvent {
    /// Máy chấm công nào báo.
    pub terminal: TerminalId,
    /// Thứ được xuất trình (cách xác thực và mã số).
    pub credential: Credential,
    /// Thời điểm **ta** nhận được, theo đồng hồ của ta. Dùng cái này cho cửa sổ ghép cặp, không dùng giờ của máy chấm công.
    pub received_at: TimeMs,
    /// Số thứ tự sự kiện do máy chấm công đánh (`serialNo`), để chống ghi trùng nhật ký khi cùng một sự kiện đến hai đường.
    pub terminal_serial: Option<u64>,
    /// Giờ ghi trên sự kiện của máy (nguyên văn), chỉ để ghi nhật ký. Hai đồng hồ có thể lệch.
    pub terminal_time: Option<String>,
}

/// Luồng sự kiện xác thực của một máy chấm công.
///
/// Mỗi máy một bản, do một task sở hữu nên dùng `&mut self`; `Send` để chuyển bản này sang task đó.
pub trait IdentitySource: Send {
    /// Chờ sự kiện kế tiếp tối đa `timeout`.
    ///
    /// - `Ok(Some(_))`: có sự kiện mới, theo thứ tự đến.
    /// - `Ok(None)`: hết `timeout` mà chưa có gì (bình thường, không phải lỗi).
    ///
    /// # Errors
    /// `PortError` (thường `Unavailable`) khi mất kết nối với máy chấm công. Adapter tự nối lại ở lần gọi sau; người gọi chỉ cần gọi tiếp
    /// (có lùi lịch), không cần tự dựng lại luồng.
    fn next_event(&mut self, timeout: DurationMs) -> PortResult<Option<IdentityEvent>>;
}

#[cfg(test)]
mod tests;
