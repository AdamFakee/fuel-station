//! Đơn vị có kiểu. Tên kiểu mang đơn vị, nên không thể cộng nhầm mililít với mili giây.
//!
//! Dùng số nguyên, không dùng số thực (khớp với dữ liệu RAW của bộ số).

/// Thể tích tính bằng mililít.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Ml(pub u64);

impl Ml {
    /// Đổi từ lít sang mililít (bão hòa khi tràn).
    #[must_use]
    pub const fn from_litres(litres: u64) -> Self {
        Self(litres.saturating_mul(1000))
    }
}

/// Mốc thời gian theo đồng hồ của hệ thống, tính bằng mili giây (epoch).
/// Lõi không tự đọc đồng hồ: mốc này đi vào qua tham số hoặc port `Clock`.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct TimeMs(pub u64);

/// Khoảng thời gian tính bằng mili giây.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DurationMs(pub u64);

impl DurationMs {
    /// Đổi từ giây sang mili giây (bão hòa khi tràn).
    #[must_use]
    pub const fn from_secs(secs: u64) -> Self {
        Self(secs.saturating_mul(1000))
    }
}

impl TimeMs {
    /// Cộng một khoảng thời gian (bão hòa khi tràn).
    #[must_use]
    pub const fn saturating_add(self, d: DurationMs) -> Self {
        Self(self.0.saturating_add(d.0))
    }

    /// Khoảng thời gian từ mốc `earlier` đến mốc này. Bằng 0 nếu `earlier` muộn hơn.
    #[must_use]
    pub const fn saturating_since(self, earlier: Self) -> DurationMs {
        DurationMs(self.0.saturating_sub(earlier.0))
    }
}
