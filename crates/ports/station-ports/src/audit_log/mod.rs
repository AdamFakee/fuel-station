//! `AuditLog`: thêm dòng nhật ký xác thực (`auth_log`). Chỉ thêm, không sửa, không xóa theo nghiệp vụ.
//!
//! Quy tắc (xem `docs/07-local-data.md` mục 6):
//! - **Ghi trước khi hành động** (write-ahead): lỗi phía sau cũng không làm mất bằng chứng "ai đã được cho mở".
//! - **Ghi cả chấp nhận lẫn từ chối**, kể cả `Unknown` và `DirectoryError`.
//! - **Không lưu sinh trắc** (ảnh mặt, mẫu vân tay): chỉ lưu mã số và kết quả.
//! - Hai mốc thời gian: `at` (đồng hồ của ta) và giờ của máy chấm công, vì hai đồng hồ có thể lệch.

use station_core::{
    Credential, PartyId, PartyKind, PortResult, PumpId, RejectReason, SessionId, TerminalId, TimeMs,
};

/// Loại dòng nhật ký.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditKind {
    /// Một credential được tra cứu và có quyết định (chấp nhận hoặc từ chối).
    Credential,
    /// Đủ tài xế và xe trong cửa sổ ghép cặp.
    PairFormed,
    /// Hết cửa sổ mà chưa đủ cặp.
    PairExpired,
    /// Sắp gửi chuỗi lệnh mở khóa xuống bộ số (ghi TRƯỚC khi gửi).
    UnlockRequested,
    /// Bộ số xác nhận đã mở khóa.
    UnlockOk,
    /// Mở khóa thất bại hoặc phải hoàn nguyên.
    UnlockFailed,
}

/// Quyết định của một lần xác thực.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditDecision {
    /// Chấp nhận.
    Accept,
    /// Từ chối (lý do ở `AuditEntry::reason`).
    Reject,
}

/// Ảnh chụp thông tin người hoặc xe tại thời điểm ghi (đổi tên sau này cũng không làm sai lịch sử).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditParty {
    /// Mã người hoặc xe.
    pub id: PartyId,
    /// Tài xế hay xe.
    pub kind: PartyKind,
    /// Tên lúc đó.
    pub name: String,
}

/// Dấu vết từ sự kiện của máy chấm công, để đối chiếu và chống ghi trùng.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalStamp {
    /// Máy nào.
    pub terminal: TerminalId,
    /// Số thứ tự sự kiện do máy đánh. Cùng (máy, số thứ tự) chỉ được ghi một lần.
    pub serial: Option<u64>,
    /// Giờ ghi trên sự kiện (nguyên văn).
    pub time: Option<String>,
}

/// Một dòng nhật ký.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEntry {
    /// Thời điểm ghi, đồng hồ của ta.
    pub at: TimeMs,
    /// Loại dòng.
    pub kind: AuditKind,
    /// Trụ nào (để thống kê theo trụ).
    pub pump: Option<PumpId>,
    /// Dấu vết từ máy chấm công.
    pub terminal: Option<TerminalStamp>,
    /// Credential đã xuất trình (chỉ mã số, không sinh trắc).
    pub credential: Option<Credential>,
    /// Người hoặc xe tra ra được.
    pub party: Option<AuditParty>,
    /// Chấp nhận hay từ chối.
    pub decision: Option<AuditDecision>,
    /// Lý do từ chối.
    pub reason: Option<RejectReason>,
    /// Phiên liên quan.
    pub session: Option<SessionId>,
    /// Thông tin thêm (JSON).
    pub detail: Option<String>,
}

impl AuditEntry {
    /// Dòng mới chỉ có thời điểm và loại; các trường còn lại để trống, gán tiếp theo nhu cầu.
    #[must_use]
    pub const fn new(at: TimeMs, kind: AuditKind) -> Self {
        Self {
            at,
            kind,
            pump: None,
            terminal: None,
            credential: None,
            party: None,
            decision: None,
            reason: None,
            session: None,
            detail: None,
        }
    }
}

/// Kết quả thêm một dòng.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppendOutcome {
    /// Đã ghi.
    Appended,
    /// Sự kiện này (cùng máy, cùng số thứ tự) đã được ghi trước đó: không ghi lại. Không phải lỗi.
    Duplicate,
}

/// Nhật ký xác thực, chỉ thêm.
pub trait AuditLog: Send + Sync {
    /// Thêm một dòng.
    ///
    /// # Errors
    /// `PortError` khi không ghi được. Với dòng `UnlockRequested`, người gọi **không được** gửi lệnh mở khóa nếu ghi lỗi (write-ahead).
    fn append(&self, entry: &AuditEntry) -> PortResult<AppendOutcome>;
}

#[cfg(test)]
mod tests;
