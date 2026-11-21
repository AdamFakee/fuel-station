//! `access-policy`: Luật hợp lệ: nhận kết quả tra cứu một người và quyết định chấp nhận hay từ chối.
//!
//! # Input
//! - [`Lookup`]: kết quả tra cứu từ `Directory`, đã gom về 3 trường hợp: tìm thấy ([`station_core::Resolved`]), không tìm
//!   thấy, hoặc lỗi khi đọc dữ liệu.
//! - Mốc thời gian hiện tại (`TimeMs`, tham số).
//!
//! # Output
//! - [`Verdict::Accept`] kèm `IdentifiedParty` (đúng kiểu mà `pairing-fsm` nhận ở `Event::Identified`).
//! - [`Verdict::Reject`] kèm lý do: `Unknown`, `Blocked`, `Expired`, `NotYetValid`, `DirectoryError`.
//!
//! # Không làm
//! - Tra cứu dữ liệu (việc của `Directory`).
//! - Đọc đồng hồ (thời gian là tham số).
//! - Có luật hạn mức (lượng xăng không giới hạn).
//! - Quyết định ô tài xế hay ô xe, ghép cặp (việc của `pairing-fsm`).
//!
//! # Thứ tự ưu tiên của các luật
//! Khi một người vi phạm nhiều luật, lý do trả về là của luật **đầu tiên** trong danh sách dưới đây (an toàn trước):
//! 1. Credential đã thu hồi --> `Blocked`
//! 2. Người hoặc xe bị cấm hoặc ngừng hoạt động --> `Blocked`
//! 3. Chưa tới ngày hiệu lực --> `NotYetValid`
//! 4. Hết hiệu lực --> `Expired`
//!
//! Hiệu lực là khoảng **nửa mở** `[valid_from, valid_to)`: đúng mốc `valid_from` đã hợp lệ, đúng mốc `valid_to` đã hết hạn.
//!
//! Chi tiết ở `README.md` cùng thư mục.

#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]
// FSM: match phải liệt kê hết các trạng thái và sự kiện, không dùng `_ =>`, để thêm biến thể mới thì trình biên dịch báo chỗ cần sửa.
#![warn(
    clippy::wildcard_enum_match_arm,
    clippy::match_wildcard_for_single_variants
)]

use station_core::{
    CredentialStatus, IdentifiedParty, PartyStatus, RejectReason, Resolved, TimeMs,
};

/// Kết quả tra cứu từ port `Directory`, gom về 3 trường hợp mà luật cần phân biệt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lookup {
    /// Tìm thấy credential trong danh mục cục bộ.
    Found(Resolved),
    /// Không có credential này trong danh mục cục bộ (dù máy chấm công có thể đã báo "hợp lệ").
    NotFound,
    /// Không đọc được dữ liệu danh mục. Phải từ chối (không chắc thì không cho qua).
    Failed,
}

/// Quyết định của luật.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Chấp nhận. Mang thông tin đã xác thực để đưa thẳng vào `pairing-fsm`.
    Accept(IdentifiedParty),
    /// Từ chối, kèm lý do.
    Reject(RejectReason),
}

/// Quyết định cho một lượt xác thực.
///
/// Hàm thuần: cùng đầu vào luôn cho cùng đầu ra.
///
/// - `Lookup::NotFound` --> `Reject(Unknown)`
/// - `Lookup::Failed` --> `Reject(DirectoryError)` (fail closed)
/// - `Lookup::Found` --> áp các luật theo thứ tự ưu tiên ở doc của crate, không vi phạm thì `Accept`
#[must_use = "Verdict phải được xử lý: bỏ quên Reject là cho qua người không hợp lệ"]
pub fn check(lookup: Lookup, now: TimeMs) -> Verdict {
    match lookup {
        Lookup::NotFound => Verdict::Reject(RejectReason::Unknown),
        Lookup::Failed => Verdict::Reject(RejectReason::DirectoryError),
        Lookup::Found(resolved) => check_found(&resolved, now),
    }
}

/// Áp các luật cho một credential đã tìm thấy. Luật nào ĐẦU TIÊN từ chối thì lý do đó được trả về.
fn check_found(resolved: &Resolved, now: TimeMs) -> Verdict {
    let rejection = credential_rejection(resolved)
        .or_else(|| status_rejection(resolved))
        .or_else(|| validity_rejection(resolved, now))
        .or_else(|| scope_rejection(resolved));

    match rejection {
        Some(reason) => Verdict::Reject(reason),
        None => Verdict::Accept(IdentifiedParty {
            party_id: resolved.person.id,
            kind: resolved.person.kind,
            method: resolved.method,
            credential_id: resolved.credential_id,
        }),
    }
}

/// Luật 1: credential đã thu hồi thì từ chối (`Blocked`).
fn credential_rejection(resolved: &Resolved) -> Option<RejectReason> {
    match resolved.credential_status {
        CredentialStatus::Active => None,
        CredentialStatus::Revoked => Some(RejectReason::Blocked),
    }
}

/// Luật 2: người hoặc xe bị cấm, hoặc ngừng hoạt động, thì từ chối (`Blocked`).
fn status_rejection(resolved: &Resolved) -> Option<RejectReason> {
    match resolved.person.status {
        PartyStatus::Active => None,
        PartyStatus::Blocked | PartyStatus::Inactive => Some(RejectReason::Blocked),
    }
}

/// Luật 3 và 4: ngoài khoảng hiệu lực `[valid_from, valid_to)`.
///
/// - `now` < `valid_from` --> `NotYetValid`
/// - `now` >= `valid_to` --> `Expired` (đúng mốc `valid_to` đã hết hạn)
/// - Không có mốc nào (`None`) thì không giới hạn phía đó.
fn validity_rejection(resolved: &Resolved, now: TimeMs) -> Option<RejectReason> {
    if let Some(from) = resolved.person.valid_from {
        if now < from {
            return Some(RejectReason::NotYetValid);
        }
    }
    if let Some(to) = resolved.person.valid_to {
        if now >= to {
            return Some(RejectReason::Expired);
        }
    }
    None
}

/// Luật 5: xe không được phép đổ ở cửa hàng này thì từ chối (`NotAllowedHere`).
///
/// Đứng cuối để xe vừa hết hạn vừa sai cửa hàng báo lý do hết hạn trước.
fn scope_rejection(resolved: &Resolved) -> Option<RejectReason> {
    if resolved.person.allowed_here {
        None
    } else {
        Some(RejectReason::NotAllowedHere)
    }
}

#[cfg(test)]
mod tests;
