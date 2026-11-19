//! Các kiểu dữ liệu về đối tượng (tài xế, xe) và phương thức xác thực.

use crate::{CredentialId, PartyId};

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
}
