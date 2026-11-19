//! Mẫu cho một thử nghiệm mới. Copy file này thành `examples/ten_cua_ban.rs` rồi chạy:
//!
//!     cargo run -p sandbox --example ten_cua_ban
//!
//! Dùng được các thư viện của dự án: montech_codec, pump_fsm, montech_sim, tokio.

fn main() {
    println!("Xin chào từ thử nghiệm mới");

    // Ví dụ dùng codec thật của dự án:
    // use montech_codec::{Header, Request, encode_request};
    // let frame = encode_request(Header { serial: 1234, epoch: 1_700_000_000 }, &Request::ReadStatus);
    // println!("{frame:02X?}");
}
