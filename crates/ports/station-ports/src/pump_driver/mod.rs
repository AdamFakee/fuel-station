//! `PumpDriver`: gửi lệnh xuống bộ số của một trụ, nhận phản hồi có kiểu.
//!
//! Một bản cho mỗi trụ (sở hữu cổng COM của trụ đó). Adapter dùng `montech-codec` để đóng khung và giải mã, lo serial, epoch, chống echo
//! của cáp USB-RS485 và thời gian chờ.
//!
//! Các kiểu ở đây là **kiểu của port**, độc lập với `pump-fsm` (port không được phụ thuộc FSM). `edge-service` đổi qua lại giữa
//! `pump_fsm::PumpCommand` và [`DriverCommand`]; hai bên có hình dạng giống nhau theo ý đồ.

use station_core::{Ml, PortResult};

/// Lệnh gửi xuống bộ số.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverCommand {
    /// Bật điều khiển từ xa (khóa bàn phím trụ). Gửi một lần khi nối bộ số. **Không có lệnh tắt**: hệ thống không có chế độ thủ công.
    RemoteOn,
    /// Cho phép bơm (mở van).
    AllowOn,
    /// Không cho bơm (đóng van, kết thúc lần bơm).
    AllowOff,
    /// Đặt lượng cần bơm.
    SetLimit(Ml),
    /// Đọc trạng thái.
    ReadStatus,
}

/// Trạng thái vật lý của bộ số.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverState {
    /// Đang khởi động.
    Starting,
    /// Chờ (cò vòi gác).
    Waiting,
    /// Đang bơm.
    Pumping,
    /// Vừa kết thúc một lần bơm.
    Finished,
}

/// Phản hồi của bộ số.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DriverReply {
    /// Bộ số xác nhận đã thực hiện lệnh này.
    Ack(DriverCommand),
    /// Trạng thái hiện tại (trả lời `ReadStatus`).
    Status {
        /// Trạng thái vật lý.
        state: DriverState,
        /// Lượng đã bơm của lần bơm hiện tại hoặc vừa xong.
        dispensed: Ml,
        /// Số thứ tự lần bơm do bộ số đánh.
        sale_seq: u32,
    },
}

/// Kênh điều khiển một bộ số. Mỗi trụ một bản, do task của trụ đó sở hữu.
pub trait PumpDriver: Send {
    /// Gửi một lệnh và chờ phản hồi tương ứng.
    ///
    /// Bộ số từ chối (status khác 0) **không** phải lỗi của hàm này: ACK thất bại trả `Err` kiểu `Rejected` để lõi biết "đã nghe thấy nhưng bị từ chối".
    ///
    /// # Errors
    /// - `Timeout`: không có phản hồi hợp lệ trong thời gian chờ.
    /// - `Unavailable`: không mở được cổng COM.
    /// - `Rejected`: bộ số trả ACK thất bại.
    /// - `InvalidData`: khung nhận về sai (CRC, độ dài...).
    fn send(&mut self, command: DriverCommand) -> PortResult<DriverReply>;
}

#[cfg(test)]
mod tests;
