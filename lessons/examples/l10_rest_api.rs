//! Bài học: Gọi REST API chuẩn Production trong Rust
//! - Sử dụng `reqwest` + `serde`
//! - Custom Error handling với `thiserror`
//! - Middleware / Interceptor pattern (Logging, Auth Header, Timeout)

use std::time::Duration;
use reqwest::header::{HeaderMap, HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use serde::{Deserialize, Serialize};
use thiserror::Error;

// ============================================================================
// 1. DATA MODELS (SERDE)
// ============================================================================
#[derive(Debug, Serialize, Deserialize)]
pub struct Todo {
    #[serde(rename = "userId")]
    pub user_id: u32,
    pub id: u32,
    pub title: String,
    pub completed: bool,
}

#[derive(Debug, Serialize)]
pub struct CreateTodoRequest<'a> {
    pub title: &'a str,
    #[serde(rename = "userId")]
    pub user_id: u32,
    pub completed: bool,
}

// ============================================================================
// 2. ERROR HANDLING CHUẨN PRODUCTION
// ============================================================================
#[derive(Debug, Error)]
pub enum ApiError {
    #[error("Lỗi mạng hoặc kết nối HTTP: {0}")]
    Network(#[from] reqwest::Error),

    #[error("Server phản hồi mã lỗi HTTP: {status} - Nội dung: {message}")]
    HttpError {
        status: reqwest::StatusCode,
        message: String,
    },

    #[error("Không thể giải mã dữ liệu JSON: {0}")]
    Serialization(#[from] serde_json::Error),
}

// ============================================================================
// 3. API CLIENT VỚI CẤU HÌNH & INTERCEPTOR PATTERN
// ============================================================================
pub struct ApiClient {
    base_url: String,
    http: reqwest::Client,
}

impl ApiClient {
    /// Khởi tạo Client với Timeout, Default Headers (Base Interceptor setup)
    pub fn new(base_url: impl Into<String>, auth_token: Option<&str>) -> Result<Self, ApiError> {
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        
        if let Some(token) = auth_token {
            let auth_header = format!("Bearer {token}");
            headers.insert(
                AUTHORIZATION,
                HeaderValue::from_str(&auth_header).expect("Token không hợp lệ"),
            );
        }

        // Cấu hình Client (Connection Pool, Timeout, Default Headers)
        let http = reqwest::Client::builder()
            .default_headers(headers)
            .timeout(Duration::from_secs(5)) // Timeout tổng cho mỗi request
            .connect_timeout(Duration::from_secs(2)) // Timeout lúc bắt tay TCP
            .build()?;

        Ok(Self {
            base_url: base_url.into(),
            http,
        })
    }

    /// Helper Interceptor: Logging & kiểm tra Status Code tập trung 1 chỗ
    async fn send_and_inspect(&self, req: reqwest::RequestBuilder) -> Result<reqwest::Response, ApiError> {
        // [Interceptor Before]: Bạn có thể log thời gian bắt đầu request ở đây
        let res = req.send().await?;

        // [Interceptor After]: Kiểm tra status code tự động
        let status = res.status();
        if !status.is_success() {
            let error_text = res.text().await.unwrap_or_else(|_| "Unknown error".into());
            return Err(ApiError::HttpError {
                status,
                message: error_text,
            });
        }

        Ok(res)
    }

    /// GET: Lấy Todo theo ID
    pub async fn get_todo(&self, id: u32) -> Result<Todo, ApiError> {
        let url = format!("{}/todos/{id}", self.base_url);
        println!("--> [GET] {url}");

        let req = self.http.get(&url);
        let res = self.send_and_inspect(req).await?;
        
        let todo: Todo = res.json().await?;
        Ok(todo)
    }

    /// POST: Tạo Todo mới
    pub async fn create_todo(&self, payload: &CreateTodoRequest<'_>) -> Result<Todo, ApiError> {
        let url = format!("{}/todos", self.base_url);
        println!("--> [POST] {url}");

        let req = self.http.post(&url).json(payload);
        let res = self.send_and_inspect(req).await?;

        let created: Todo = res.json().await?;
        Ok(created)
    }
}

// ============================================================================
// 4. MAIN TEST
// ============================================================================
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("=== DEMO GỌI REST API CHUẨN PRODUCTION TRONG RUST ===\n");

    let client = ApiClient::new("https://jsonplaceholder.typicode.com", Some("my_secret_token_123"))?;

    // --- TEST 1: GET REQUEST THÀNH CÔNG ---
    println!("--- TEST 1: Lấy Todo số 1 ---");
    match client.get_todo(1).await {
        Ok(todo) => {
            println!("<-- [200 OK] Nhận được: {:?}", todo);
            println!("    Tiêu đề: {}\n", todo.title);
        }
        Err(e) => eprintln!("❌ Lỗi: {e}\n"),
    }

    // --- TEST 2: POST REQUEST TẠO DỮ LIỆU ---
    println!("--- TEST 2: Tạo Todo mới ---");
    let new_todo = CreateTodoRequest {
        title: "Học cách gọi REST API bằng Reqwest trong Rust",
        user_id: 1,
        completed: false,
    };
    match client.create_todo(&new_todo).await {
        Ok(created) => {
            println!("<-- [201 Created] Server trả về Todo mới: {:?}\n", created);
        }
        Err(e) => eprintln!("❌ Lỗi: {e}\n"),
    }

    // --- TEST 3: XỬ LÝ LỖI 404 (HANDLE ERROR) ---
    println!("--- TEST 3: Cố tình gọi ID không tồn tại (Test HttpError 404) ---");
    match client.get_todo(99999).await {
        Ok(res) => println!("Nhận được: {res:?}"),
        Err(ApiError::HttpError { status, message }) => {
            println!("🎯 Đã bắt đúng lỗi HTTP Error! Mã: {status}");
            println!("   Chi tiết: {message}\n");
        }
        Err(e) => println!("Lỗi khác: {e}\n"),
    }

    Ok(())
}
