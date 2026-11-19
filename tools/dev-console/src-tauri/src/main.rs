//! Dev console: công cụ dev để XEM và KIỂM TRA hệ thống. Không phải mã chạy thật, không triển khai lên mini server.
//!
//! Raw: mới có một lệnh `ping` để thử cầu nối giữa giao diện (`../ui`) và Rust. Xem `README.md`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// Lệnh thử: giao diện gọi `invoke('ping')`, Rust trả một chuỗi.
#[tauri::command]
fn ping() -> String {
    "dev-console sẵn sàng".to_string()
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![ping])
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| eprintln!("không chạy được dev-console: {e}"));
}
