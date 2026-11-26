//! Trạng thái MONG MUỐN của một người trên máy chấm công: thứ máy phải có sau khi đồng bộ xong.
//!
//! Đơn vị đồng bộ xuống một máy là một NGƯỜI. Kiểu này gom mọi thứ của người đó mà máy cần biết (hồ sơ, thẻ, mặt...), đọc từ danh mục
//! cục bộ. `sync-planner` băm nó thành dấu vân tay và dựng chuỗi lệnh từ nó; `PartyRepo` dựng nó từ DB.
//!
//! **Thêm kiểu nhận diện mới (ví dụ vân tay):** thêm một trường vào đây (cùng chỗ đọc ở adapter lưu trữ), rồi sửa đúng hai hàm
//! thuần của `sync-planner` (`person_fingerprint`, `person_steps`). Xem `crates/domain/sync-planner/README.md`.

use crate::{CredentialId, PartyId, PartyStatus, TimeMs};

/// Khuôn mặt đang hoạt động của một người.
///
/// Chỉ ghi nhận mặt là ai (mã credential) và ở phiên bản nào; ảnh không nằm ở đây (lớn, và đổi ảnh luôn đổi phiên bản).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalFace {
    /// Mã credential của mặt (`credential.id`).
    pub credential: CredentialId,
    /// Phiên bản của credential.
    pub version: u64,
    /// Phiên bản của ảnh (`face_image.version`); `None` là chưa có ảnh. Ảnh đổi mà credential giữ nguyên thì giá trị này đổi.
    pub image_version: Option<u64>,
}

/// Một người như máy chấm công PHẢI có.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalPerson {
    /// Mã người (`party.id`).
    pub id: PartyId,
    /// Mã nhân viên (`party.code`): khóa của người trên máy (`employeeNo`).
    pub code: String,
    /// Tên hiển thị.
    pub name: String,
    /// Trạng thái. Chỉ người `Active` mới có mặt trên máy.
    pub status: PartyStatus,
    /// Bắt đầu có hiệu lực.
    pub valid_from: Option<TimeMs>,
    /// Hết hiệu lực.
    pub valid_to: Option<TimeMs>,
    /// Số các thẻ NFC đang hoạt động (thứ tự bất kỳ, `sync-planner` tự sắp).
    pub cards: Vec<String>,
    /// Khuôn mặt đang hoạt động (nhiều mặt cùng hoạt động thì lấy mặt mới nhất: máy giữ một mặt cho mỗi người).
    pub face: Option<TerminalFace>,
}
