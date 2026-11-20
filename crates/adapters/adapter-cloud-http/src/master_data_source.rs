//! Cài `MasterDataSource` bằng dữ liệu giả (server thật chưa có).
//!
//! [`MockMasterData`] giữ một "nhật ký thay đổi" trong bộ nhớ. Cursor là vị trí đã kéo tới trong nhật ký (một số dưới dạng chuỗi); mỗi lần kéo trả
//! tối đa `page_size` thay đổi kể từ cursor. [`MockMasterData::publish`] nối thêm thay đổi để thử kéo tăng dần.
//!
//! Khi có server thật, thay bằng bản gọi HTTP và đổi JSON sang `Change` (xem README); phần còn lại của hệ thống không phải đổi.

use std::sync::Mutex;

use station_core::{PortError, PortResult};
use station_ports::master_data_source::{Change, Cursor, MasterDataSource, PullBatch};

use crate::mock_data::{MockConfig, initial_changes};

/// Nguồn danh mục giả.
pub struct MockMasterData {
    log: Mutex<Vec<Change>>,
    page_size: usize,
}

impl MockMasterData {
    /// Nguồn với dữ liệu ban đầu theo `config` (mặc định: 300 tài xế, 150 xe, 3 trụ).
    #[must_use]
    pub fn new(config: &MockConfig) -> Self {
        Self::from_changes(initial_changes(config), config.page_size)
    }

    /// Nguồn với danh sách thay đổi cho trước.
    #[must_use]
    pub fn from_changes(changes: Vec<Change>, page_size: usize) -> Self {
        Self {
            log: Mutex::new(changes),
            // Lô rỗng làm vòng kéo không bao giờ tiến: tối thiểu 1.
            page_size: page_size.max(1),
        }
    }

    /// Nối thêm thay đổi mới vào cuối nhật ký (mô phỏng server vừa có cập nhật). Cursor cũ kéo tiếp sẽ nhận phần này.
    pub fn publish(&self, changes: Vec<Change>) {
        if let Ok(mut log) = self.log.lock() {
            log.extend(changes);
        }
    }

    /// Tổng số thay đổi trong nhật ký.
    #[must_use]
    pub fn len(&self) -> usize {
        self.log.lock().map_or(0, |log| log.len())
    }

    /// Nhật ký có rỗng không.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl MasterDataSource for MockMasterData {
    fn pull(&self, since: Option<&Cursor>) -> PortResult<PullBatch> {
        let start = match since {
            None => 0,
            Some(Cursor(text)) => text
                .parse::<usize>()
                .map_err(|_| PortError::invalid_data(format!("cursor không hợp lệ: {text:?}")))?,
        };
        let log = self
            .log
            .lock()
            .map_err(|_| PortError::internal("nhật ký dữ liệu giả bị hỏng (mutex)"))?;
        // Cursor vượt cuối nhật ký (vd server làm lại từ đầu) thì coi như đã hết, không lỗi.
        let begin = start.min(log.len());
        let end = (begin + self.page_size).min(log.len());
        Ok(PullBatch {
            changes: log.get(begin..end).unwrap_or_default().to_vec(),
            next_cursor: Cursor(end.to_string()),
            has_more: end < log.len(),
        })
    }
}
