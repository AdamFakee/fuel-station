//! `Announcer`: phát thông báo cho tài xế tại trụ (loa của máy chấm công, hoặc bíp).
//!
//! Lỗi chỉ để ghi log: **thông báo hỏng không được ảnh hưởng việc điều khiển bơm**. Vì vậy người gọi nên bỏ qua `Err` sau khi log.

use station_core::{PortResult, PumpId, RejectReason};

/// Nội dung thông báo. Adapter quyết định nói bằng giọng nào, tiếng nào, hay chỉ bíp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prompt {
    /// Trụ đã sẵn sàng, mời bóp cò.
    Ready,
    /// Nhắc bóp cò (chờ lâu chưa bóp).
    RemindToStart,
    /// Trụ đã khóa, trở về rảnh.
    Locked,
    /// Hết thời gian chờ bóp cò.
    Timeout,
    /// Có sự cố (mở khóa thất bại...).
    Error,
    /// Một lượt quẹt bị từ chối, kèm lý do.
    Rejected(RejectReason),
}

/// Phát thông báo tại một trụ.
pub trait Announcer: Send + Sync {
    /// Phát `prompt` tại trụ `pump`.
    ///
    /// # Errors
    /// `PortError` khi không phát được (máy chấm công tắt, mất mạng). Chỉ ghi log, không dừng việc khác.
    fn announce(&self, pump: PumpId, prompt: Prompt) -> PortResult<()>;
}

#[cfg(test)]
mod tests;
