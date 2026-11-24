//! Kiểm tra `sync_overview` trên DB và cấu hình thật ở máy dev (không bật dịch vụ).
//! Chạy: `cargo test --test sync_overview -- --ignored --nocapture`

#[test]
#[ignore = "cần dev/edge-local.conf và DB do dịch vụ tạo"]
fn sync_overview_reads_real_data() {
    let conf = r"D:\fuel-station\dev\edge-local.conf";
    let db = r"D:\fuel-station\dev\data-local\edge.db";
    let overview = dev_console::service::sync_overview(conf, db).expect("sync_overview");
    println!("{}", serde_json::to_string_pretty(&overview).unwrap());
    assert!(overview["devices"].is_array());
    assert!(!overview.to_string().contains("password"), "không được lộ mật khẩu");
}

#[test]
#[ignore = "cần máy chấm công 192.168.1.17 trong mạng"]
fn terminal_directory_reads_real_device() {
    let db = r"D:\fuel-station\dev\data-local\edge.db";
    let result = dev_console::ops::terminal_directory(db, "T-TR-2026-0005").expect("đọc máy");
    println!("{}", serde_json::to_string_pretty(&result).unwrap());
    assert!(result["rows"].is_array());
}
