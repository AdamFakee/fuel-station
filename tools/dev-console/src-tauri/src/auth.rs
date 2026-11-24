//! Đăng nhập bằng tài khoản quản trị của server (cùng tài khoản dùng cho trang admin).
//!
//! - Phiên chỉ nằm trong BỘ NHỚ của tiến trình: tắt app là mất, không ghi ra đĩa, không có "nhớ đăng nhập".
//! - Token không bao giờ trả về giao diện; giao diện chỉ biết "đã đăng nhập" và hồ sơ hiển thị.
//! - Chỉ tài khoản có quyền `sync.monitor:view` (xem trạng thái trạm và đồng bộ: vai trò ADMIN và IT) mới vào được.
//! - Mọi lệnh khác bị chặn ở lớp Rust khi chưa đăng nhập (xem `allowed`), không chỉ ẩn ở giao diện.

use std::sync::Mutex;
use std::time::Duration;

use serde_json::{json, Value};

/// Quyền tối thiểu để dùng dev-console.
pub const REQUIRED_PERMISSION: &str = "sync.monitor:view";

struct Session {
    server: String,
    token: String,
    profile: Value,
}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);

fn lock() -> std::sync::MutexGuard<'static, Option<Session>> {
    SESSION.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Lệnh được chạy khi CHƯA đăng nhập: chỉ những gì cần để đăng nhập (tìm tệp cấu hình, hỏi địa chỉ server).
pub fn allowed(command: &str) -> bool {
    matches!(command, "auth_login" | "auth_status" | "auth_logout" | "auth_server_url" | "discover" | "pick_file") || lock().is_some()
}

/// Hồ sơ của phiên hiện tại (không có token), `None` nếu chưa đăng nhập.
pub fn status() -> Option<Value> {
    lock().as_ref().map(|s| s.profile.clone())
}

/// Địa chỉ server trong edge.conf, để điền sẵn vào form đăng nhập (không trả các khóa khác như token).
pub fn server_url(conf_path: &str) -> Option<String> {
    crate::ops::read_edge_conf(conf_path)
        .ok()?
        .iter()
        .find(|row| row["key"] == "server_url")
        .and_then(|row| row["value"].as_str().map(str::to_string))
        .filter(|v| !v.is_empty())
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(10)).build()
}

/// Câu báo lỗi của server (`{"error": {"message": ...}}` hoặc tương tự), không có thì mô tả theo mã HTTP.
fn server_message(response: ureq::Response) -> String {
    let status = response.status();
    let body: Value = response.into_string().ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Value::Null);
    let message = body["error"]["message"]
        .as_str()
        .or_else(|| body["message"].as_str())
        .or_else(|| body["error"].as_str())
        .map(str::to_string);
    message.unwrap_or_else(|| match status {
        401 => "Tên đăng nhập hoặc mật khẩu không đúng".to_string(),
        403 => "Tài khoản không được phép đăng nhập".to_string(),
        429 => "Đăng nhập sai quá nhiều lần, hãy thử lại sau".to_string(),
        other => format!("Server trả về lỗi {other}"),
    })
}

/// Đăng nhập. Thành công khi tài khoản đúng VÀ có quyền `sync.monitor:view`; ngược lại gỡ phiên vừa tạo trên server và báo rõ lý do.
pub fn login(server: &str, tenant_code: &str, username: &str, password: &str) -> Result<Value, String> {
    let base = server.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("Chưa có địa chỉ server".to_string());
    }
    if username.trim().is_empty() || password.is_empty() {
        return Err("Hãy nhập tên đăng nhập và mật khẩu".to_string());
    }
    let response = agent()
        .post(&format!("{base}/v1/auth/login"))
        .set("Content-Type", "application/json")
        .send_string(&json!({ "tenant_code": tenant_code.trim(), "username": username.trim(), "password": password, "remember_me": false }).to_string());
    let body: Value = match response {
        Ok(r) => r
            .into_string()
            .map_err(|e| format!("Server trả dữ liệu không đọc được: {e}"))
            .and_then(|text| serde_json::from_str(&text).map_err(|e| format!("Server trả dữ liệu không đọc được: {e}")))?,
        Err(ureq::Error::Status(_, r)) => return Err(server_message(r)),
        Err(e) => return Err(format!("Không kết nối được server {base}: {e}")),
    };

    let token = body["token"].as_str().ok_or("Server không trả token")?.to_string();
    let user = &body["user"];
    let has_permission = user["permissions"].as_array().is_some_and(|list| list.iter().any(|p| p == REQUIRED_PERMISSION));
    if !has_permission {
        // Không giữ phiên của người không đủ quyền
        let _ = agent().post(&format!("{base}/v1/auth/logout")).set("Authorization", &format!("Bearer {token}")).call();
        let role = user["role_name"].as_str().unwrap_or("hiện tại");
        return Err(format!("Vai trò {role} không có quyền dùng công cụ này (cần quyền xem trạng thái trạm và đồng bộ: ADMIN hoặc IT)"));
    }
    if user["must_change_password"].as_bool().unwrap_or(false) {
        let _ = agent().post(&format!("{base}/v1/auth/logout")).set("Authorization", &format!("Bearer {token}")).call();
        return Err("Tài khoản đang bị yêu cầu đổi mật khẩu, hãy đăng nhập trang admin để đổi trước".to_string());
    }

    let profile = json!({
        "full_name": user["full_name"],
        "username": user["username"],
        "role_name": user["role_name"],
        "role_code": user["role_code"],
        "tenant_name": user["tenant_name"],
        "server": base,
    });
    *lock() = Some(Session { server: base.to_string(), token, profile: profile.clone() });
    Ok(profile)
}

/// Đăng xuất: báo server huỷ phiên (nếu được) rồi xoá khỏi bộ nhớ.
pub fn logout() {
    let session = lock().take();
    if let Some(s) = session {
        // Ngắn hạn để không làm chậm việc tắt app khi mất mạng
        let quick = ureq::AgentBuilder::new().timeout(Duration::from_secs(3)).build();
        let _ = quick.post(&format!("{}/v1/auth/logout", s.server)).set("Authorization", &format!("Bearer {}", s.token)).call();
    }
}
