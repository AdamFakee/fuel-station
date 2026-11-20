//! `PartyRepo`: ghi danh mục và cấu hình trạm cục bộ: áp thay đổi, cursor, trạng thái đồng bộ xuống máy chấm công.
//!
//! Server là nơi DUY NHẤT sửa, và đây là đường ghi **duy nhất** vào các bảng `party`, `credential`, `pump`, `sensor`, `terminal`:
//! không có API nào khác sửa các bảng đó tại máy cục bộ (xem `docs/07-local-data.md` mục 2.3 và 2.4). Đọc để tra người là việc của `Directory`.

use station_core::{CredentialId, PartyId, PortResult, TerminalId, TimeMs};

use crate::master_data_source::{Cursor, PullBatch, PumpRecord, SensorRecord, TerminalRecord};
use crate::terminal_admin::TerminalCommand;

/// Kết quả áp một lô thay đổi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApplyReport {
    /// Số thay đổi đã áp.
    pub applied: usize,
    /// Số thay đổi bỏ qua vì bản đang có mới hơn hoặc bằng (áp lại không hại).
    pub skipped_stale: usize,
}

/// Cấu hình đầy đủ của một trụ, đọc từ DB cục bộ. Cảm biến hoặc máy chấm công có thể thiếu (cấu hình chưa đủ).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PumpSetup {
    /// Trụ.
    pub pump: PumpRecord,
    /// Cảm biến.
    pub sensor: Option<SensorRecord>,
    /// Máy chấm công.
    pub terminal: Option<TerminalRecord>,
}

/// Một bản ghi cần có trên máy chấm công.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SyncRecord {
    /// Người hoặc xe.
    Person(PartyId),
    /// Thẻ.
    Card(CredentialId),
    /// Khuôn mặt.
    Face(CredentialId),
}

/// Khóa một dòng đồng bộ: bản ghi nào, trên máy nào.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SyncKey {
    /// Máy chấm công.
    pub terminal: TerminalId,
    /// Bản ghi.
    pub record: SyncRecord,
}

/// Máy phải có hay không còn bản ghi này.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncAction {
    /// Thêm hoặc cập nhật.
    Upsert,
    /// Xóa.
    Delete,
}

/// Một dòng đồng bộ còn việc (`terminal_sync`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncRow {
    /// Khóa dòng.
    pub key: SyncKey,
    /// Việc cần làm.
    pub action: SyncAction,
    /// Phiên bản mong muốn.
    pub desired_version: u64,
    /// Phiên bản đã đẩy (`None` là máy chưa từng có).
    pub pushed_version: Option<u64>,
    /// Số lần đã thử và lỗi.
    pub attempts: u32,
}

/// Việc làm tiếp sau một lần đẩy lỗi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncFailure {
    /// Thử lại từ thời điểm này.
    RetryAt(TimeMs),
    /// Quá số lần: đánh dấu `dead`, cảnh báo, không tự bỏ.
    Dead,
}

/// Danh mục và cấu hình trạm cục bộ (đường ghi).
pub trait PartyRepo: Send + Sync {
    /// Cursor đã lưu (`None` là chưa kéo lần nào).
    ///
    /// # Errors
    /// `PortError` khi không đọc được.
    fn cursor(&self) -> PortResult<Option<Cursor>>;

    /// Áp cả lô thay đổi trong **một giao dịch**: ghi danh mục, đặt các dòng đồng bộ liên quan về `pending`, rồi dời cursor tới
    /// `batch.next_cursor`. Lỗi giữa chừng thì không có gì được ghi (cursor không dời).
    ///
    /// Chỉ áp bản có `version` lớn hơn bản đang có; bản cũ hơn hoặc bằng thì bỏ qua (xem [`ApplyReport`]).
    ///
    /// # Errors
    /// `Conflict` nếu lô vi phạm ràng buộc (ví dụ hai trụ cùng cổng COM, hoặc credential nhắc tới người chưa có); `InvalidData` nếu bản ghi sai
    /// (ví dụ `version` bằng 0); `PortError` khi không ghi được. Thứ tự trong lô: người phải đứng trước credential của họ.
    fn apply(&self, batch: &PullBatch, now: TimeMs) -> PortResult<ApplyReport>;

    /// Cấu hình trạm hiện tại, mỗi trụ một phần tử.
    ///
    /// # Errors
    /// `PortError` khi không đọc được.
    fn station_config(&self) -> PortResult<Vec<PumpSetup>>;

    /// Tối đa `limit` dòng đồng bộ còn việc và đã đến hạn (`pending`, hoặc `failed` đã đến `next_attempt_at`).
    ///
    /// # Errors
    /// `PortError` khi không đọc được.
    fn pending_sync(&self, now: TimeMs, limit: usize) -> PortResult<Vec<SyncRow>>;

    /// Dựng lệnh gửi xuống máy chấm công cho một dòng đồng bộ (tên, mã nhân viên, số thẻ, ảnh mặt... đọc từ danh mục cục bộ).
    ///
    /// `Ok(None)` nghĩa là chưa dựng được lệnh (ví dụ khuôn mặt chưa có ảnh): dòng đó nên để lại, không phải lỗi.
    ///
    /// # Errors
    /// `NotFound` nếu bản ghi mà dòng nhắc tới không còn trong danh mục; `PortError` khi không đọc được.
    fn command_for(&self, row: &SyncRow) -> PortResult<Option<TerminalCommand>>;

    /// Ghi nhận đã đẩy xong bản ghi tới `version` trên máy.
    ///
    /// # Errors
    /// `NotFound` nếu không có dòng; `Conflict` nếu bước chuyển trạng thái không hợp lệ.
    fn mark_synced(&self, key: &SyncKey, version: u64, at: TimeMs) -> PortResult<()>;

    /// Ghi nhận đẩy lỗi: tăng số lần thử, lưu thông báo lỗi, hẹn thử lại hoặc `dead` theo `failure`.
    ///
    /// # Errors
    /// `NotFound` nếu không có dòng; `Conflict` nếu bước chuyển trạng thái không hợp lệ.
    fn mark_sync_failed(
        &self,
        key: &SyncKey,
        error: &str,
        failure: SyncFailure,
        at: TimeMs,
    ) -> PortResult<()>;

    /// Người vận hành gửi lại: đưa mọi dòng `dead` về `pending`. Trả số dòng đã đưa về.
    ///
    /// # Errors
    /// `PortError` khi không ghi được.
    fn requeue_dead_sync(&self, at: TimeMs) -> PortResult<usize>;
}

#[cfg(test)]
mod tests;
