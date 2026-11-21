//! `FileMasterData`: cài `MasterDataSource` bằng một tệp [`Catalog`] trên đĩa (thay server khi dev).
//!
//! - **Cursor** là `revision` của tệp. Kéo với cursor bằng `revision` hiện tại thì trả lô rỗng; khác (hoặc chưa có cursor) thì trả TOÀN BỘ catalog
//!   (mọi thực thể kèm `version`): `PartyRepo::apply` chỉ áp bản mới hơn nên áp lại không hại, và với dữ liệu dev thì gọn.
//! - Đọc tệp mỗi lần kéo, nên sửa tệp (bằng `dev-console` hoặc tay) là chu kỳ đồng bộ kế tiếp thấy.
//! - Tệp chưa có thì `Unavailable` (như chưa có mạng): hệ thống chờ và thử lại. Tệp hỏng hoặc sai nội dung thì `InvalidData` (không áp nửa vời).

use std::path::{Path, PathBuf};

use station_core::{PortError, PortResult};
use station_ports::master_data_source::{Cursor, MasterDataSource, PullBatch};

use crate::catalog::{Catalog, CatalogError};

/// Nguồn danh mục đọc từ tệp.
pub struct FileMasterData {
    path: PathBuf,
}

impl FileMasterData {
    /// Nguồn đọc tệp `path` (chưa đọc gì).
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Đường dẫn tệp.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Đọc và kiểm tra một tệp catalog.
///
/// # Errors
/// `Unavailable` nếu không có tệp hoặc không đọc được; `InvalidData` nếu JSON hỏng hoặc nội dung sai.
pub fn load_catalog(path: &Path) -> PortResult<Catalog> {
    let text = std::fs::read_to_string(path).map_err(|error| {
        PortError::unavailable(format!(
            "chưa đọc được tệp danh mục {}: {error}",
            path.display()
        ))
    })?;
    let catalog: Catalog = serde_json::from_str(&text).map_err(|error| {
        PortError::invalid_data(format!(
            "tệp danh mục {} không đúng JSON: {error}",
            path.display()
        ))
    })?;
    catalog
        .validate()
        .map_err(|error: CatalogError| PortError::invalid_data(format!("danh mục sai: {error}")))?;
    Ok(catalog)
}

impl MasterDataSource for FileMasterData {
    fn pull(&self, since: Option<&Cursor>) -> PortResult<PullBatch> {
        let catalog = load_catalog(&self.path)?;
        let current = Cursor(catalog.revision.to_string());
        if since == Some(&current) {
            return Ok(PullBatch {
                changes: Vec::new(),
                next_cursor: current,
                has_more: false,
            });
        }
        let changes = catalog
            .to_changes()
            .map_err(|error| PortError::invalid_data(format!("danh mục sai: {error}")))?;
        Ok(PullBatch {
            changes,
            next_cursor: current,
            has_more: false,
        })
    }
}
