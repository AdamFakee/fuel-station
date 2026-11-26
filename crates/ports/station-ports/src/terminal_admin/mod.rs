//! `TerminalAdmin`: thêm, sửa, xóa người, thẻ, mặt trên máy chấm công (đường quản trị, khác với luồng sự kiện của `IdentitySource`).
//!
//! Mọi lệnh đều là **upsert hoặc xóa theo mã**: làm lại nhiều lần không hại, nên thử lại an toàn. Thứ tự đúng (thêm người trước rồi mới thêm
//! thẻ và mặt; xóa hết thẻ của người trước khi thêm lại thẻ) do `sync-planner` quyết (`person_steps`), adapter chỉ thực hiện từng lệnh.

use station_core::{PortResult, TerminalId, TimeMs};

use crate::master_data_source::FaceSource;

/// Một lệnh quản trị gửi xuống máy chấm công. `employee_no` là `party.code`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalCommand {
    /// Thêm hoặc cập nhật một người.
    UpsertPerson {
        /// Mã nhân viên (`party.code`).
        employee_no: String,
        /// Tên hiển thị.
        name: String,
        /// Bắt đầu có hiệu lực.
        valid_from: Option<TimeMs>,
        /// Hết hiệu lực.
        valid_to: Option<TimeMs>,
    },
    /// Xóa một người (kèm mọi thẻ và mặt của người đó trên máy).
    DeletePerson {
        /// Mã nhân viên.
        employee_no: String,
    },
    /// Thêm hoặc cập nhật một thẻ của người.
    UpsertCard {
        /// Mã nhân viên của chủ thẻ.
        employee_no: String,
        /// Số thẻ.
        card_no: String,
    },
    /// Xóa một thẻ theo số thẻ (công cụ dev dùng khi gỡ thẻ tay; đồng bộ tự động dùng `DeleteAllCards`).
    DeleteCard {
        /// Số thẻ.
        card_no: String,
    },
    /// Xóa HẾT thẻ của một người (không xóa người). Máy trả thành công dù người không tồn tại hoặc không có thẻ.
    DeleteAllCards {
        /// Mã nhân viên.
        employee_no: String,
    },
    /// Thêm hoặc cập nhật khuôn mặt của người.
    UpsertFace {
        /// Mã nhân viên.
        employee_no: String,
        /// Nguồn ảnh (adapter tải về và thu nhỏ trước khi đẩy).
        image: FaceSource,
    },
    /// Xóa khuôn mặt của người.
    DeleteFace {
        /// Mã nhân viên.
        employee_no: String,
    },
}

/// Quản trị máy chấm công.
pub trait TerminalAdmin: Send + Sync {
    /// Thực hiện một lệnh trên máy `terminal`.
    ///
    /// Xóa thứ không còn trên máy **không** phải lỗi (coi như xong).
    ///
    /// # Errors
    /// `Unavailable` hoặc `Timeout` khi máy không liên lạc được (thử lại được); `Rejected` khi máy từ chối lệnh (dữ liệu sai, thử lại y nguyên vẫn bị từ chối).
    fn apply(&self, terminal: &TerminalId, command: &TerminalCommand) -> PortResult<()>;
}

#[cfg(test)]
mod tests;
