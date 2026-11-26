//! `PartyRepo`: ghi danh mục và cấu hình trạm cục bộ: áp thay đổi, cursor, trạng thái đồng bộ xuống máy chấm công.
//!
//! Server là nơi DUY NHẤT sửa, và đây là đường ghi **duy nhất** vào các bảng `party`, `credential`, `pump`, `sensor`, `terminal`:
//! không có API nào khác sửa các bảng đó tại máy cục bộ (xem `docs/07-local-data.md` mục 2.3 và 2.4). Đọc để tra người là việc của `Directory`.

use station_core::{CredentialId, PartyId, PortResult, PumpId, TerminalId, TerminalPerson, TimeMs};

use crate::master_data_source::{
    Cursor, FaceSource, PullBatch, PumpRecord, SensorRecord, TerminalRecord,
};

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

/// Khóa một dòng đồng bộ: người nào, trên máy nào. Đơn vị đồng bộ xuống một máy là MỘT NGƯỜI.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SyncKey {
    /// Máy chấm công.
    pub terminal: TerminalId,
    /// Người (hoặc xe) cần được đưa về đúng trạng thái trên máy.
    pub party: PartyId,
}

/// Một dòng đồng bộ còn việc (`terminal_sync`): người này cần được xem lại trên máy này.
///
/// Dòng `pending` chưa chắc cần gửi lệnh: người gọi so dấu vân tay mong muốn (từ [`PartyRepo::person_state`]) với `pushed_fingerprint`;
/// giống nhau thì chỉ cần đánh dấu xong, không gọi máy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncRow {
    /// Khóa dòng.
    pub key: SyncKey,
    /// "Thế hệ" của dòng (tăng mỗi lần danh mục đổi liên quan tới người này); đưa lại cho `mark_synced` để không đánh dấu xong nhầm
    /// khi người đó lại đổi trong lúc đang đẩy.
    pub generation: u64,
    /// Dấu vân tay của lần đẩy thành công gần nhất (`None` là máy chưa từng nhận, hoặc đã bị bỏ vì lần đẩy dở).
    pub pushed_fingerprint: Option<String>,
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

    /// Tối đa `limit` dòng đồng bộ còn việc và đã đến hạn (`pending`, hoặc `failed` đã đến `next_attempt_at`). Mỗi dòng là một người trên một máy.
    ///
    /// # Errors
    /// `PortError` khi không đọc được.
    fn pending_sync(&self, now: TimeMs, limit: usize) -> PortResult<Vec<SyncRow>>;

    /// Trạng thái MONG MUỐN của một người trên máy chấm công, đọc từ danh mục cục bộ (hồ sơ, các thẻ đang hoạt động, mặt đang hoạt động).
    /// `sync-planner` băm nó thành dấu vân tay và dựng chuỗi lệnh từ nó.
    ///
    /// # Errors
    /// `NotFound` nếu người không còn trong danh mục; `PortError` khi không đọc được.
    fn person_state(&self, party: PartyId) -> PortResult<TerminalPerson>;

    /// Nguồn ảnh của một credential mặt. `Ok(None)` là chưa có ảnh (không phải lỗi): người đó chưa đẩy được, để lại `pending`.
    ///
    /// # Errors
    /// `PortError` khi không đọc được.
    fn face_source(&self, credential: CredentialId) -> PortResult<Option<FaceSource>>;

    /// Bỏ dấu vân tay đã đẩy của dòng: gọi TRƯỚC khi gửi lệnh đầu tiên của một lần đẩy. Lần đẩy bị dở giữa chừng (máy tắt, lỗi) để máy ở
    /// trạng thái lưng chừng; nếu dấu vân tay cũ còn đó mà sau đó người này đổi về đúng trạng thái cũ thì sẽ bị coi là "máy đã đúng" và bỏ qua nhầm.
    ///
    /// # Errors
    /// `NotFound` nếu không có dòng; `PortError` khi không ghi được.
    fn forget_pushed(&self, key: &SyncKey) -> PortResult<()>;

    /// Ghi nhận đã đẩy xong người này tới dấu vân tay `fingerprint` trên máy. `generation` là thế hệ của dòng lúc đọc: người đã đổi tiếp
    /// trong lúc đẩy (thế hệ cao hơn) thì dòng vẫn `pending` để đẩy lại.
    ///
    /// # Errors
    /// `NotFound` nếu không có dòng; `Conflict` nếu bước chuyển trạng thái không hợp lệ.
    fn mark_synced(
        &self,
        key: &SyncKey,
        fingerprint: &str,
        generation: u64,
        at: TimeMs,
    ) -> PortResult<()>;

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

    /// Chuẩn bị dọn một máy chấm công của trụ đã ngừng: đưa mọi dòng người của máy về `pending`, bỏ dấu vân tay đã đẩy, rồi trả về
    /// những người hệ thống có thể đã đẩy xuống máy đó. Bỏ dấu vân tay TRƯỚC khi gửi lệnh xóa để trụ được bật lại giữa chừng thì mọi
    /// người được đẩy lại đủ.
    ///
    /// # Errors
    /// `PortError` khi không đọc, ghi được.
    fn begin_terminal_cleanup(&self, terminal: &TerminalId) -> PortResult<Vec<PartyId>>;

    /// Xóa cấu hình của một trụ ĐANG TẮT: trụ, cảm biến, máy chấm công và các dòng đồng bộ của máy. Lịch sử bơm giữ nguyên.
    /// Trả `false` nếu trụ không còn hoặc đã được bật lại (không xóa gì).
    ///
    /// # Errors
    /// `PortError` khi không ghi được.
    fn remove_disabled_pump(&self, pump: PumpId) -> PortResult<bool>;

    /// Đưa các dòng `dead` của MỘT máy về `pending`: gọi khi kết nối tới máy được nạp mới (máy vừa thêm, cấu hình máy đổi, hoặc
    /// dịch vụ vừa khởi động), vì lỗi cũ có thể do cấu hình cũ. Trả số dòng đã đưa về.
    ///
    /// # Errors
    /// `PortError` khi không ghi được.
    fn requeue_dead_sync_for(&self, terminal: &TerminalId, at: TimeMs) -> PortResult<usize>;

    /// Người vận hành gửi lại: đưa mọi dòng `dead` về `pending`. Trả số dòng đã đưa về.
    ///
    /// # Errors
    /// `PortError` khi không ghi được.
    fn requeue_dead_sync(&self, at: TimeMs) -> PortResult<usize>;
}

#[cfg(test)]
mod tests;
