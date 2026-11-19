//! Mẫu cho một thử nghiệm mới. Copy file này thành `examples/ten_cua_ban.rs` rồi chạy:
//!
//!     cargo run -p sandbox --example ten_cua_ban
//!
//! Có sẵn `tokio`. Muốn thử code của dự án (ví dụ `station-core`): `cargo add -p sandbox --path crates/domain/station-core`.
//! Sandbox không bị luật lint và ranh giới của dự án, nên dùng `println!`, `unwrap()` thoải mái.

fn main() {
    println!("Xin chào từ thử nghiệm mới");
}
