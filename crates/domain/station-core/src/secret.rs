//! Giá trị bí mật (mật khẩu máy chấm công...): không bao giờ lọt ra log.

use std::fmt;

/// Một giá trị bí mật. `Debug` luôn in `Secret(***)` nên có `{:?}` cả struct chứa nó cũng không lộ.
///
/// Cố ý không có `Display` và không derive `serde`: muốn lấy giá trị thật phải gọi [`Secret::expose`], để dễ tìm mọi chỗ đang dùng
/// giá trị thật (đăng nhập vào máy chấm công).
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// Tạo từ chuỗi.
    pub fn new(secret: impl Into<String>) -> Self {
        Self(secret.into())
    }

    /// Lấy giá trị thật. Chỉ gọi ở chỗ thật sự cần (đăng nhập), không bao giờ để ghi log.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
    }
}
