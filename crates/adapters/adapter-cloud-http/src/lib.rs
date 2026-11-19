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
mod cloud_sink;
mod master_data_source;

#[cfg(test)]
mod tests;
