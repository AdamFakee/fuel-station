//! `station-testkit`: Bản giả (fake) của mọi port, bộ test hợp đồng (contract) và dữ liệu mẫu thật.
//!
//! # Input
//! - Kịch bản do bài test dựng: chuỗi credential, trạng thái bộ số, mốc thời gian.
//!
//! # Output
//! - Bản giả cài các port, và hàm test hợp đồng cho từng port.
//!
//! # Không làm
//! - Được dùng trong code chạy thật (chỉ dùng làm dev-dependency).
//! - Phụ thuộc adapter hay FSM.
//! - Dùng thư viện mock tự động: viết fake bằng tay.
//!
//! Chi tiết ở `README.md` cùng thư mục.

pub mod announcer;
pub mod clock;
pub mod cloud;
pub mod contract;
pub mod directory;
pub mod identity;
pub mod pump;
pub mod store;
pub mod terminal;

#[cfg(test)]
mod tests;
