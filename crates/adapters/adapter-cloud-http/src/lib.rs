//! `adapter-cloud-http`: Nói chuyện với cloud: kéo thay đổi danh mục và đẩy outbox. Cài `MasterDataSource` và `CloudSink`.
//!
//! # Input
//! - `pull(since cursor)` từ `MasterDataSource`.
//! - Envelope từ `CloudSink.publish`.
//!
//! # Output
//! - Danh sách `Change` có version (party, credential, ảnh, thu hồi).
//! - Kết quả gửi: thành công, thử lại được, hoặc từ chối hẳn.
//!
//! # Không làm
//! - Ghi DB.
//! - Gọi máy chấm công.
//! - Giữ trạng thái đồng bộ (việc của `sync-fsm`).
//!
//! Chi tiết ở `README.md` cùng thư mục.

mod auth;
mod catalog;
mod cloud_sink;
mod file_source;
mod http_common;
mod http_sink;
mod http_source;
mod master_data_source;
mod mock_data;

pub use catalog::{
    CATALOG_FORMAT, Catalog, CatalogError, CredentialEntry, CredentialMethod, CredentialState,
    PersonEntry, PersonKind, PersonStatus, PumpEntry, SensorEntry, TerminalEntry,
};
pub use file_source::{FileMasterData, load_catalog};

pub use http_common::{HttpSettings, format_rfc3339, parse_rfc3339, stable_id};
pub use http_sink::HttpCloudSink;
pub use http_source::HttpMasterData;

pub use cloud_sink::MockCloudSink;
pub use master_data_source::MockMasterData;
pub use mock_data::{MockConfig, driver_party_id, initial_changes, update_wave, vehicle_party_id};

#[cfg(test)]
mod tests;
