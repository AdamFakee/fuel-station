//! `Directory`: tra `Credential` -> `Resolved` (người hoặc xe kèm thông tin credential) | không tìm thấy. Chỉ đọc.
//!
//! # Port là gì
//! Một **hợp đồng**: nói "tra được người theo credential", không nói tra bằng gì. `edge-service` chỉ biết trait này;
//! `adapter-sqlite` cài đặt nó bằng SQL, `station-testkit` cài đặt bằng `HashMap` để test.
//!
//! # Ba kết quả, ba cách thể hiện
//! | Tình huống | Giá trị trả về |
//! |---|---|
//! | Tìm thấy | `Ok(Some(resolved))` |
//! | Không có credential này | `Ok(None)`: đây là câu trả lời bình thường, **không phải lỗi** |
//! | Không đọc được dữ liệu | `Err(PortError)` |
//!
//! `edge-service` gom ba kết quả này thành `access_policy::Lookup` (`Found`, `NotFound`, `Failed`). Port không làm việc đó vì port
//! không được phụ thuộc domain.
//!
//! # Không làm
//! - Quyết định có cho qua hay không (việc của `access-policy`).
//! - Ghi dữ liệu (ghi là việc của `PartyRepo`).
//! - Chỉ trả credential đã thu hồi hay người bị cấm thì **vẫn trả**, kèm trạng thái, để luật quyết định và để ghi log đúng lý do.

use station_core::{Credential, PortResult, Resolved};

/// Danh mục tài xế và xe cục bộ, chỉ đọc.
///
/// `Send + Sync` để dùng chung giữa các task của các trụ.
pub trait Directory: Send + Sync {
    /// Tra một credential.
    ///
    /// - `Ok(Some(_))`: tìm thấy người hoặc xe sở hữu credential, kèm trạng thái của người và của credential.
    /// - `Ok(None)`: danh mục cục bộ không có credential này.
    ///
    /// # Errors
    /// `PortError` khi không đọc được dữ liệu (DB hỏng, bị khóa...). Người gọi phải **từ chối** (fail closed), không được coi như "không có".
    fn resolve(&self, credential: &Credential) -> PortResult<Option<Resolved>>;
}

#[cfg(test)]
mod tests;
