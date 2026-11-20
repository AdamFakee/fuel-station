//! `sync-planner`: Hàm thuần: từ các bản ghi cần đẩy, sinh danh sách lệnh xuống máy chấm công theo đúng thứ tự.
//!
//! # Input
//! - [`CatalogItem`]: danh mục cục bộ, mỗi mục gồm bản ghi (người, thẻ, mặt), hành động (upsert hoặc xóa) và phiên bản mong muốn.
//! - [`TerminalProgress`]: mỗi máy chấm công đã có những bản ghi nào, ở phiên bản nào (đã đẩy).
//!
//! # Output
//! - `Vec<TerminalOp>`: lệnh cần gửi, theo thứ tự an toàn (xem bên dưới), máy này xong mới tới máy kế.
//!
//! # Không làm
//! - Gọi máy chấm công.
//! - Đọc DB.
//! - Giữ trạng thái giữa các lần gọi.
//!
//! # Quy tắc
//! - **Mọi mục đều được lập kế hoạch cho mọi máy** (tài xế và xe không gắn với trụ). Máy mới chưa đẩy gì thì nhận TOÀN BỘ
//!   danh mục, không chỉ thay đổi mới.
//! - **Upsert** cần đẩy khi máy chưa có, hoặc phiên bản đã đẩy thấp hơn phiên bản mong muốn.
//! - **Xóa** cần đẩy khi máy đang có bản ghi ở phiên bản thấp hơn. Máy chưa từng có bản ghi thì khỏi xóa (không có gì để xóa).
//! - **Thứ tự trong một máy**: thêm người, thêm thẻ, thêm mặt, rồi xóa mặt, xóa thẻ, xóa người. (Máy chấm công cần có người
//!   trước rồi mới nhận thẻ và mặt; xóa ngược lại để không để thẻ mồ côi.) Trong cùng một nhóm giữ nguyên thứ tự đầu vào.
//!
//! Chi tiết ở `README.md` cùng thư mục.

#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]
// FSM: match phải liệt kê hết các trạng thái và sự kiện, không dùng `_ =>`, để thêm biến thể mới thì trình biên dịch báo chỗ cần sửa.
#![warn(
    clippy::wildcard_enum_match_arm,
    clippy::match_wildcard_for_single_variants
)]

use std::collections::HashMap;

use station_core::{CredentialId, PartyId, TerminalId};

/// Một bản ghi trong danh mục: người hoặc xe, thẻ, hoặc khuôn mặt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Record {
    /// Người hoặc xe (`party.id`).
    Person(PartyId),
    /// Thẻ của một người hoặc xe (`credential.id` có `method = card`).
    Card(CredentialId),
    /// Khuôn mặt của một tài xế (`credential.id` có `method = face`).
    Face(CredentialId),
}

/// Việc cần làm với bản ghi trên máy chấm công.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Thêm hoặc cập nhật (làm lại nhiều lần không hại).
    Upsert,
    /// Xóa theo mã (xóa bản ghi không còn thì không hại).
    Delete,
}

/// Một mục của danh mục cục bộ (nguồn sự thật).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogItem {
    /// Bản ghi nào.
    pub record: Record,
    /// Máy chấm công phải có (`Upsert`) hay không còn (`Delete`) bản ghi này.
    pub action: Action,
    /// Phiên bản mong muốn (`version` trong danh mục cục bộ).
    pub desired_version: u64,
}

/// Một bản ghi đã được đẩy lên máy chấm công, ở phiên bản nào.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PushedRecord {
    /// Bản ghi nào.
    pub record: Record,
    /// Phiên bản đã đẩy (`terminal_sync.pushed_version`).
    pub version: u64,
}

/// Tiến độ của một máy chấm công: những gì đã đẩy xuống nó. Máy mới thì `pushed` rỗng.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalProgress {
    /// Máy chấm công nào.
    pub terminal: TerminalId,
    /// Những bản ghi đã đẩy xuống máy này.
    pub pushed: Vec<PushedRecord>,
}

/// Một lệnh gửi xuống một máy chấm công.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalOp {
    /// Máy nhận lệnh.
    pub terminal: TerminalId,
    /// Thêm/cập nhật hay xóa.
    pub action: Action,
    /// Bản ghi nào.
    pub record: Record,
    /// Phiên bản mà lệnh này đưa máy tới (ghi vào `pushed_version` khi thành công).
    pub version: u64,
}

/// Lập kế hoạch đẩy danh mục xuống các máy chấm công.
///
/// Hàm thuần: cùng đầu vào luôn cho cùng kế hoạch. Chạy lại khi đã đẩy xong thì ra danh sách rỗng.
#[must_use]
pub fn plan(catalog: &[CatalogItem], terminals: &[TerminalProgress]) -> Vec<TerminalOp> {
    terminals
        .iter()
        .flat_map(|progress| plan_for_terminal(catalog, progress))
        .collect()
}

/// Kế hoạch cho một máy, đã sắp theo thứ tự an toàn.
fn plan_for_terminal(catalog: &[CatalogItem], progress: &TerminalProgress) -> Vec<TerminalOp> {
    let pushed_versions: HashMap<Record, u64> = progress
        .pushed
        .iter()
        .map(|pushed| (pushed.record, pushed.version))
        .collect();

    let mut due: Vec<&CatalogItem> = catalog
        .iter()
        .filter(|item| needs_push(item, pushed_versions.get(&item.record).copied()))
        .collect();
    // Sắp ổn định: các mục cùng nhóm giữ thứ tự đầu vào.
    due.sort_by_key(|item| phase(item.action, item.record));

    due.into_iter()
        .map(|item| TerminalOp {
            terminal: progress.terminal.clone(),
            action: item.action,
            record: item.record,
            version: item.desired_version,
        })
        .collect()
}

/// Mục này có cần gửi xuống máy không, biết máy đang có bản ghi ở phiên bản `pushed` (`None` là chưa từng có).
fn needs_push(item: &CatalogItem, pushed: Option<u64>) -> bool {
    match (item.action, pushed) {
        // Upsert: máy chưa có, hoặc đang có bản cũ hơn.
        (Action::Upsert, None) => true,
        (Action::Upsert, Some(version)) => version < item.desired_version,
        // Xóa: máy chưa từng có thì khỏi xóa; đang có bản cũ hơn thì xóa; đã xóa rồi (phiên bản bằng) thì thôi.
        (Action::Delete, None) => false,
        (Action::Delete, Some(version)) => version < item.desired_version,
    }
}

/// Thứ tự thực hiện: số nhỏ làm trước.
///
/// Thêm: người, thẻ, mặt. Xóa: mặt, thẻ, người (ngược lại).
const fn phase(action: Action, record: Record) -> u8 {
    match (action, record) {
        (Action::Upsert, Record::Person(_)) => 0,
        (Action::Upsert, Record::Card(_)) => 1,
        (Action::Upsert, Record::Face(_)) => 2,
        (Action::Delete, Record::Face(_)) => 3,
        (Action::Delete, Record::Card(_)) => 4,
        (Action::Delete, Record::Person(_)) => 5,
    }
}

#[cfg(test)]
mod tests;
