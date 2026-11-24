//! Dev console: công cụ dev để SỬA danh mục (trạm, tài xế, xe, thẻ, mặt), ĐẨY người xuống máy chấm công, THỬ thiết bị và XEM DB.
//! Không phải mã chạy thật, không triển khai lên mini server. Xem `README.md`.
//!
//! Mỗi lệnh `#[tauri::command]` chỉ nối giao diện (`../ui`) với `ops` (dùng chung với máy chủ MCP `dev_mcp`).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use dev_console::{auth, ops};
use serde_json::Value;

/// Hộp thoại chọn tệp. `kind`: `image`, `db`, `conf` hoặc `json`.
#[tauri::command]
async fn pick_file(kind: String) -> Option<String> {
    let dialog = rfd::AsyncFileDialog::new();
    let dialog = match kind.as_str() {
        "image" => dialog.add_filter("Ảnh", &["jpg", "jpeg", "png"]),
        "db" => dialog.add_filter("SQLite", &["db", "sqlite", "sqlite3"]),
        "conf" => dialog.add_filter("Cấu hình", &["conf", "txt"]),
        _ => dialog.add_filter("JSON", &["json"]),
    };
    dialog.pick_file().await.map(|f| f.path().to_string_lossy().into_owned())
}

#[tauri::command]
fn read_edge_conf(path: String) -> Result<Vec<Value>, String> {
    ops::read_edge_conf(&path)
}

#[tauri::command]
fn db_overview(path: String) -> Result<Value, String> {
    ops::db_overview(&path)
}

#[tauri::command]
fn discover() -> ops::Discovered {
    ops::discover()
}

#[tauri::command]
fn dashboard(path: String) -> Result<Value, String> {
    ops::dashboard(&path)
}

#[tauri::command]
fn session_list(path: String, pump_id: Option<i64>, state: Option<String>, limit: Option<i64>) -> Result<Vec<Value>, String> {
    ops::session_list(&path, pump_id, state, limit.unwrap_or(100))
}

#[tauri::command]
fn session_detail(path: String, session_id: i64) -> Result<Value, String> {
    ops::session_detail(&path, session_id)
}

// ---------- điều khiển edge-service thật ----------

#[tauri::command]
fn service_status(conf: String) -> Value {
    dev_console::service::status(&conf)
}

#[tauri::command]
async fn service_start(conf: String) -> Result<Value, String> {
    dev_console::service::start(&conf)
}

#[tauri::command]
async fn service_stop(conf: String) -> Result<Value, String> {
    dev_console::service::stop(&conf)
}

#[tauri::command]
fn service_log(conf: String, lines: Option<usize>) -> Result<Vec<String>, String> {
    dev_console::service::log_tail(&conf, lines.unwrap_or(200))
}

#[tauri::command]
async fn server_config(conf: String, show_password: Option<bool>) -> Result<Value, String> {
    dev_console::service::server_config(&conf, show_password.unwrap_or(false))
}

#[tauri::command]
async fn sync_overview(conf: String, db: String) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || dev_console::service::sync_overview(&conf, &db))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn person_sync(db: String, party_id: i64) -> Result<Vec<Value>, String> {
    dev_console::ops::person_sync(&db, party_id)
}

#[tauri::command]
fn terminal_sync_retry(db: String, party_id: Option<i64>) -> Result<usize, String> {
    dev_console::ops::terminal_sync_retry(&db, party_id)
}

#[tauri::command]
async fn person_remove(db: String, party_id: i64) -> Result<Vec<ops::StepOutcome>, String> {
    tauri::async_runtime::spawn_blocking(move || dev_console::ops::remove_party_from_terminals(&db, party_id))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn service_sync_now(conf: String) -> Result<(), String> {
    dev_console::service::sync_now(&conf)
}

#[tauri::command]
async fn terminal_directory(db: String, terminal_id: String) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || dev_console::ops::terminal_directory(&db, &terminal_id))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn terminal_remove_user(db: String, terminal_id: String, employee_no: String) -> Result<Vec<ops::StepOutcome>, String> {
    tauri::async_runtime::spawn_blocking(move || dev_console::ops::terminal_remove_user(&db, &terminal_id, &employee_no))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn auth_status() -> Option<Value> {
    auth::status()
}

#[tauri::command]
fn auth_server_url(conf: String) -> Option<String> {
    auth::server_url(&conf)
}

#[tauri::command]
async fn auth_login(server: String, tenant_code: String, username: String, password: String) -> Result<Value, String> {
    auth::login(&server, &tenant_code, &username, &password)
}

#[tauri::command]
async fn auth_logout() {
    auth::logout();
}

#[tauri::command]
fn pump_detail(path: String, pump_id: i64) -> Result<Value, String> {
    ops::pump_detail(&path, pump_id)
}

#[tauri::command]
fn outbox_retry(path: String, id: Option<i64>) -> Result<usize, String> {
    ops::outbox_retry(&path, id)
}

fn main() {
    let handler: Box<dyn Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync> = Box::new(tauri::generate_handler![
            auth_status,
            auth_server_url,
            auth_login,
            auth_logout,
            pick_file,
            read_edge_conf,
            db_overview,
            discover,
            dashboard,
            session_list,
            session_detail,
            service_status,
            service_start,
            service_stop,
            service_log,
            sync_overview,
            person_sync,
            terminal_directory,
            terminal_remove_user,
            person_remove,
            service_sync_now,
            terminal_sync_retry,
            server_config,
            pump_detail,
            outbox_retry,
    ]);
    tauri::Builder::default()
        // Chưa đăng nhập thì chỉ chạy được các lệnh phục vụ đăng nhập; mọi lệnh khác bị từ chối ngay ở đây.
        .invoke_handler(move |invoke| {
            if !auth::allowed(invoke.message.command()) {
                invoke.resolver.reject("Chưa đăng nhập: hãy đăng nhập bằng tài khoản quản trị");
                return true;
            }
            handler(invoke)
        })
        // Đóng cửa sổ là đăng xuất và xoá phiên khỏi bộ nhớ
        .on_window_event(|_window, event| {
            if let tauri::WindowEvent::CloseRequested { .. } = event {
                auth::logout();
            }
        })
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| eprintln!("không chạy được dev-console: {e}"));
}
