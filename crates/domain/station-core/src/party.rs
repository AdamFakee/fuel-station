//! Các kiểu dữ liệu về đối tượng (tài xế, xe) và phương thức xác thực.

use crate::{CredentialId, PartyId, TimeMs};

/// Loại đối tượng: tài xế hoặc xe.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PartyKind {
    /// Tài xế (người vận hành xe).
    Driver,
    /// Phương tiện (xe).
    Vehicle,
}

/// Phương thức xác thực danh tính.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Method {
    /// Thẻ từ / NFC / Mifare.
    Card,
    /// Nhận diện khuôn mặt.
    Face,
    /// Nhận diện vân tay.
    Fingerprint,
}

/// Thứ mà một lần xác thực đưa ra: cách xác thực và mã số. KHÔNG nói đó là tài xế hay xe (việc đó do `Directory` tra ra).
///
/// `external_id` là cardNo (thẻ) hoặc employeeNo (mặt, vân tay), đúng như máy chấm công báo.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Credential {
    /// Cách xác thực.
    pub method: Method,
    /// Mã số do máy chấm công báo.
    pub external_id: String,
}

/// Thông tin đối tượng sau khi đã xác thực thành công.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentifiedParty {
    /// Mã đối tượng (`party.id`).
    pub party_id: PartyId,
    /// Loại đối tượng: tài xế hoặc xe.
    pub kind: PartyKind,
    /// Phương thức đã dùng để xác thực.
    pub method: Method,
    /// Mã phương tiện xác thực (`credential.id`).
    pub credential_id: CredentialId,
}

/// Lý do từ chối xác thực hoặc ghép cặp.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RejectReason {
    /// Không tìm thấy thông tin trong danh mục cục bộ.
    Unknown,
    /// Bị khóa hoặc không hoạt động.
    Blocked,
    /// Đã hết hạn hiệu lực.
    Expired,
    /// Chưa đến thời gian hiệu lực.
    NotYetValid,
    /// Sai loại phương tiện/người (ví dụ thẻ tài xế quẹt vào vị trí xe).
    WrongKind,
    /// Lỗi khi đọc dữ liệu danh mục (fail-closed).
    DirectoryError,
    /// Xe có trong danh mục nhưng không được phép đổ ở cửa hàng này (cloud đánh dấu `allowed_here = false`).
    NotAllowedHere,
}

/// Trạng thái của một người hoặc xe trong danh mục (`party.status`).
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PartyStatus {
    /// Đang hoạt động.
    Active,
    /// Bị cấm.
    Blocked,
    /// Ngừng hoạt động.
    Inactive,
}

/// Trạng thái của một phương tiện xác thực (`credential.status`).
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CredentialStatus {
    /// Còn hiệu lực.
    Active,
    /// Đã thu hồi (mất thẻ, đổi thẻ...).
    Revoked,
}

/// Thông tin người hoặc xe trong danh mục.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    /// Mã đối tượng (`party.id`).
    pub id: PartyId,
    /// Loại đối tượng.
    pub kind: PartyKind,
    /// Mã hiển thị / mã nhân viên / biển số xe.
    pub code: String,
    /// Tên tài xế hoặc mô tả xe.
    pub name: String,
    /// Trạng thái trong danh mục.
    pub status: PartyStatus,
    /// Bắt đầu có hiệu lực (gồm đúng mốc này). `None` là không giới hạn đầu.
    pub valid_from: Option<TimeMs>,
    /// Hết hiệu lực kể từ đúng mốc này (không gồm mốc). `None` là không giới hạn cuối.
    pub valid_to: Option<TimeMs>,
    /// Được phép đổ ở cửa hàng này. Chỉ có nghĩa với xe; tài xế luôn `true` (tài xế không gắn cửa hàng).
    pub allowed_here: bool,
}

/// Kết quả tra cứu THÀNH CÔNG một credential trong danh mục cục bộ: người hoặc xe sở hữu nó, kèm thông tin về chính credential.
///
/// Là đầu ra của port `Directory` (khi tìm thấy) và là đầu vào của `access-policy`.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// Người hoặc xe sở hữu credential.
    pub person: Person,
    /// Mã credential đã tra ra (`credential.id`).
    pub credential_id: CredentialId,
    /// Cách xác thực của credential này.
    pub method: Method,
    /// Trạng thái credential (đã thu hồi hay chưa).
    pub credential_status: CredentialStatus,
}
