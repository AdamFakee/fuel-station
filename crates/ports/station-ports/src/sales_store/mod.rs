//! `SalesStore`: lưu phiên đổ và giao dịch bơm. Lưu giao dịch **cùng lúc** ghi outbox, trong một giao dịch của adapter.
//!
//! "Một giao dịch" nghĩa là hoặc có cả `sale`, trạng thái phiên và dòng outbox, hoặc không có gì. Lõi không biết và không cần biết
//! adapter làm bằng SQLite hay thứ gì khác, chỉ dựa vào cam kết này (xem `docs/07-local-data.md` mục 5).

use station_core::{
    CredentialId, Ml, PartyId, PortResult, PumpId, SensorSerial, SessionId, TimeMs,
};

/// Trạng thái của một phiên đổ (khớp `fuel_session.state`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    /// Đã ghép cặp tài xế và xe.
    Paired,
    /// Đang gửi chuỗi lệnh mở khóa.
    Unlocking,
    /// Đã mở khóa, chờ bóp cò.
    Ready,
    /// Đang bơm.
    Pumping,
    /// Bơm xong (trạng thái cuối).
    Completed,
    /// Mở khóa thất bại (trạng thái cuối).
    EnableFailed,
    /// Hết giờ chờ bóp cò (trạng thái cuối).
    TimedOut,
    /// Đứt giữa chừng khi đang bơm (trạng thái cuối).
    Aborted,
    /// Hủy trước khi bơm (trạng thái cuối).
    Cancelled,
}

/// Thông tin để mở một phiên mới ngay khi ghép cặp xong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSession {
    /// Tài xế.
    pub driver: PartyId,
    /// Xe.
    pub vehicle: PartyId,
    /// Credential tài xế đã dùng.
    pub driver_credential: CredentialId,
    /// Credential xe đã dùng.
    pub vehicle_credential: CredentialId,
    /// Trụ nào (để thống kê, chống thất thoát; không phải để phân quyền).
    pub pump: PumpId,
    /// Ảnh chụp tên trụ lúc đó.
    pub pump_name: String,
    /// Lúc ghép cặp, đồng hồ của ta.
    pub paired_at: TimeMs,
}

/// Một giao dịch bơm. Số liệu tiền giữ dạng RAW như bộ số trả, không quy đổi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSale {
    /// Phiên mà giao dịch thuộc về (mỗi phiên tối đa một giao dịch).
    pub session: SessionId,
    /// Serial bộ số đã bán lượt này.
    pub sensor_serial: SensorSerial,
    /// Số thứ tự lần bơm do bộ số đánh. Cùng (serial, số thứ tự) chỉ lưu một lần.
    pub sale_seq: u32,
    /// Lượng thực bơm.
    pub pumped: Ml,
    /// Số tiền RAW của bộ số.
    pub cost_raw: Option<u64>,
    /// Đơn giá RAW.
    pub price_raw: Option<u64>,
    /// Tổng lượng tích lũy sau lần bơm (mililít).
    pub total_ml: Option<u64>,
    /// Tổng tiền tích lũy RAW.
    pub total_cash_raw: Option<u64>,
    /// Khung gốc dạng hex, để đối soát.
    pub raw_hex: Option<String>,
    /// Lúc bắt đầu bơm.
    pub started_at: Option<TimeMs>,
    /// Lúc kết thúc bơm.
    pub finished_at: Option<TimeMs>,
    /// Ảnh chụp tên tài xế lúc bán.
    pub driver_name: String,
    /// Ảnh chụp tên xe lúc bán.
    pub vehicle_name: String,
    /// Biển số lúc bán.
    pub plate: Option<String>,
}

/// Kết quả lưu giao dịch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOutcome {
    /// Đã lưu (kèm chuyển phiên sang `Completed` và ghi outbox `sale.completed`).
    Saved,
    /// Lần bơm này (cùng serial và số thứ tự) đã được lưu trước đó: không lưu lại. Không phải lỗi, để ghi lại nhiều lần không hại.
    Duplicate,
}

/// Lưu phiên đổ và giao dịch bơm.
pub trait SalesStore: Send + Sync {
    /// Mở một phiên mới ở trạng thái `Paired`, trả mã phiên.
    ///
    /// # Errors
    /// `PortError` khi không ghi được.
    fn open_session(&self, session: &NewSession) -> PortResult<SessionId>;

    /// Đổi trạng thái phiên. Vào trạng thái cuối không có bơm (`TimedOut`, `EnableFailed`, `Cancelled`) thì adapter ghi outbox `session.closed`
    /// trong cùng giao dịch.
    ///
    /// # Errors
    /// `Conflict` nếu bước chuyển không hợp lệ (ví dụ từ trạng thái cuối); `NotFound` nếu không có phiên.
    fn set_session_state(&self, session: SessionId, to: SessionState, at: TimeMs)
    -> PortResult<()>;

    /// Lưu giao dịch, chuyển phiên sang `Completed` và ghi outbox `sale.completed`: tất cả trong **một** giao dịch.
    ///
    /// # Errors
    /// `PortError` khi không ghi được (khi đó không có gì được ghi). Lưu trùng không phải lỗi: trả [`SaveOutcome::Duplicate`].
    fn save_sale(&self, sale: &NewSale) -> PortResult<SaveOutcome>;
}

#[cfg(test)]
mod tests;
