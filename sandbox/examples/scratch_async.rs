//! Mẫu cho thử nghiệm async/Tokio. Chạy:  cargo run -p sandbox --example scratch_async

use std::time::Duration;
use tokio::time::sleep;

#[tokio::main]
async fn main() {
    println!("bắt đầu");
    sleep(Duration::from_millis(100)).await;
    println!("sau 100ms");
}
