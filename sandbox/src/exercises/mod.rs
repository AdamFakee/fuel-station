//! Bộ bài tập, mỗi file một bài, đi theo thứ tự các bài học.
//!
//! Cách làm: mở file, thay mọi `todo!()` bằng code thật, rồi chạy test:
//!
//! ```text
//! cargo test -p sandbox ex01        (chạy riêng bài 1)
//! cargo test -p sandbox             (chạy tất cả)
//! ```
//!
//! Test đỏ vì `todo!()` là bình thường: đó là việc bạn cần làm. Phần TEST ở cuối mỗi file là đề bài,
//! đừng sửa nó cho dễ qua. Kẹt quá thì xem `sandbox/solutions/` (đáp án tham khảo) sau khi đã tự thử.

pub mod ex01_basics;
pub mod ex02_structs;
pub mod ex03_errors;
pub mod ex04_collections;
pub mod ex05_ownership;
pub mod ex06_fsm;
pub mod ex07_bytes;
