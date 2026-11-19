//! Định danh có kiểu: không thể truyền nhầm serial trụ bơm vào chỗ cần mã người.

/// Mã của một trụ bơm (`pump.id`, do server cấp). Ổn định: thay cảm biến thì mã trụ không đổi.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PumpId(pub i64);

/// Serial của cảm biến (bộ số Montech), nằm trong khung RS-485, ví dụ 1234. Khác với [`PumpId`].
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SensorSerial(pub u32);

/// Mã của một người hoặc xe trong dữ liệu cục bộ (`party.id`).
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PartyId(pub i64);

/// Mã của một phương tiện xác thực (`credential.id`).
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CredentialId(pub i64);

/// Mã của một lượt đổ (`fuel_session.id`).
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionId(pub i64);

/// Mã của một máy chấm công (hỗ trợ nhiều máy).
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TerminalId(String);

impl TerminalId {
    /// Tạo từ chuỗi bất kỳ.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// Chuỗi mã.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
