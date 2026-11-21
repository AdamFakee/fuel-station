//! Lớp HTTP mỏng tới một máy chấm công: [`Http`] là trait nhỏ **nội bộ của adapter** (không phải port của lõi); [`UreqHttp`] là bản thật dùng `ureq`
//! kèm xác thực Digest. Tách ra để `terminal_admin` và `announcer` test được bằng bản giả, không cần máy thật.
//!
//! **Chưa kiểm chứng trên thiết bị thật** (không có máy trong lúc viết): phần này chỉ được biên dịch và kiểm bằng clippy; các test chạm máy thật là
//! `#[ignore = "hardware"]`.

use std::io::Read;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use md5::{Digest, Md5};
use station_core::{DurationMs, PortError, PortResult, Secret};

use crate::digest::{Challenge, authorization, parse_challenge};
use crate::pacing::{PacedReader, RealTicker};

/// Phương thức HTTP dùng tới.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpMethod {
    /// `GET`.
    Get,
    /// `PUT`.
    Put,
    /// `POST`.
    Post,
}

impl HttpMethod {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Put => "PUT",
            Self::Post => "POST",
        }
    }
}

/// Thân yêu cầu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    /// Không có thân.
    Empty,
    /// Thân có sẵn.
    Bytes {
        /// Giá trị `Content-Type`.
        content_type: String,
        /// Nội dung.
        data: Vec<u8>,
    },
    /// Thân gửi từng khung đúng nhịp thời gian thực (âm thanh).
    Paced {
        /// Giá trị `Content-Type`.
        content_type: String,
        /// Toàn bộ dữ liệu.
        data: Vec<u8>,
        /// Số byte mỗi khung.
        chunk: usize,
        /// Khoảng cách giữa hai khung.
        interval: DurationMs,
    },
}

/// Một yêu cầu ISAPI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    /// Phương thức.
    pub method: HttpMethod,
    /// Đường dẫn kèm query, ví dụ `/ISAPI/AccessControl/UserInfo/SetUp?format=json`.
    pub path: String,
    /// Thân.
    pub body: Body,
    /// Thời gian chờ tối đa cho cả yêu cầu.
    pub timeout: DurationMs,
}

/// Phản hồi. Mã khác 2xx **không** phải lỗi ở tầng này: người gọi tự phân loại.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    /// Mã trạng thái HTTP.
    pub status: u16,
    /// Thân phản hồi.
    pub body: Vec<u8>,
}

/// Gửi một yêu cầu tới một máy chấm công cụ thể.
pub trait Http: Send + Sync {
    /// Gửi yêu cầu và đợi phản hồi.
    ///
    /// # Errors
    /// `Timeout` nếu quá thời gian chờ; `Unavailable` nếu không nối được hoặc đứt giữa chừng.
    fn send(&self, request: &HttpRequest) -> PortResult<HttpResponse>;
}

/// Mở luồng sự kiện dài hạn (`alertStream`).
pub trait StreamOpener: Send {
    /// Mở kết nối và trả luồng byte (multipart). Mỗi lần gọi là một kết nối mới.
    ///
    /// # Errors
    /// `Unavailable` nếu không nối được; `Rejected` nếu sai tài khoản.
    fn open(&self) -> PortResult<Box<dyn Read + Send>>;
}

/// Địa chỉ và tài khoản của một máy chấm công.
#[derive(Debug, Clone)]
pub struct TerminalEndpoint {
    /// Địa chỉ IP.
    pub host: String,
    /// Cổng.
    pub port: u16,
    /// Dùng https hay không.
    pub https: bool,
    /// Tên đăng nhập.
    pub username: String,
    /// Mật khẩu (không bao giờ ghi log).
    pub password: Secret,
}

impl TerminalEndpoint {
    fn base_url(&self) -> String {
        let scheme = if self.https { "https" } else { "http" };
        format!("{scheme}://{}:{}", self.host, self.port)
    }
}

/// Bản thật: `ureq` với xác thực Digest. Nhớ thử thách (nonce) để các lời gọi sau gửi `Authorization` ngay.
pub struct UreqHttp {
    endpoint: TerminalEndpoint,
    agent: ureq::Agent,
    stream_agent: ureq::Agent,
    challenge: Mutex<Option<Challenge>>,
    nonce_count: AtomicU64,
}

impl UreqHttp {
    /// Chuẩn bị kết nối tới `endpoint` (chưa làm I/O).
    #[must_use]
    pub fn new(endpoint: TerminalEndpoint) -> Self {
        Self {
            endpoint,
            agent: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(5))
                .build(),
            // Luồng sự kiện không có hạn tổng; chỉ giới hạn thời gian im lặng giữa hai lần đọc.
            stream_agent: ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(5))
                .timeout_read(Duration::from_secs(120))
                .build(),
            challenge: Mutex::new(None),
            nonce_count: AtomicU64::new(0),
        }
    }

    /// Chuỗi ngẫu nhiên phía client cho Digest (`cnonce`): băm thời gian và bộ đếm.
    fn cnonce(&self) -> String {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let count = self.nonce_count.load(Ordering::Relaxed);
        let digest = Md5::digest(format!("{nanos}:{count}").as_bytes());
        digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
    }

    /// Lấy thử thách mới bằng một lời gọi không xác thực (máy trả `401` kèm `WWW-Authenticate`).
    fn refresh_challenge(&self) -> PortResult<Challenge> {
        let url = format!("{}/ISAPI/System/deviceInfo", self.endpoint.base_url());
        let header = match self.agent.get(&url).timeout(Duration::from_secs(10)).call() {
            Err(ureq::Error::Status(401, response)) => {
                response.header("WWW-Authenticate").map(str::to_string)
            }
            Ok(_) | Err(ureq::Error::Status(_, _)) => None,
            Err(ureq::Error::Transport(error)) => return Err(transport_error(&error)),
        };
        let challenge = header
            .as_deref()
            .and_then(parse_challenge)
            .ok_or_else(|| PortError::rejected("máy không đưa thử thách Digest hợp lệ"))?;
        if let Ok(mut slot) = self.challenge.lock() {
            *slot = Some(challenge.clone());
        }
        self.nonce_count.store(0, Ordering::Relaxed);
        Ok(challenge)
    }

    fn current_challenge(&self) -> PortResult<Challenge> {
        let cached = self.challenge.lock().ok().and_then(|slot| slot.clone());
        match cached {
            Some(challenge) => Ok(challenge),
            None => self.refresh_challenge(),
        }
    }

    /// Header `Authorization` cho một yêu cầu (tăng `nc` mỗi lần).
    fn authorization(&self, method: HttpMethod, path: &str) -> PortResult<String> {
        let challenge = self.current_challenge()?;
        let nc =
            u32::try_from(self.nonce_count.fetch_add(1, Ordering::Relaxed) + 1).unwrap_or(u32::MAX);
        Ok(authorization(
            &challenge,
            &self.endpoint.username,
            &self.endpoint.password,
            method.as_str(),
            path,
            nc,
            &self.cnonce(),
        ))
    }

    fn send_once(&self, agent: &ureq::Agent, request: &HttpRequest) -> PortResult<ureq::Response> {
        let url = format!("{}{}", self.endpoint.base_url(), request.path);
        let authorization = self.authorization(request.method, &request.path)?;
        let mut builder = agent
            .request(request.method.as_str(), &url)
            .set("Authorization", &authorization);
        // Thời gian chờ 0 nghĩa là không giới hạn tổng (luồng sự kiện dài hạn): đặt 0 ms sẽ hết hạn ngay lập tức.
        if request.timeout.0 > 0 {
            builder = builder.timeout(Duration::from_millis(request.timeout.0));
        }
        let result = match &request.body {
            Body::Empty => builder.send_bytes(&[]),
            Body::Bytes { content_type, data } => {
                builder.set("Content-Type", content_type).send_bytes(data)
            }
            Body::Paced {
                content_type,
                data,
                chunk,
                interval,
            } => builder
                .set("Content-Type", content_type)
                // Khai báo độ dài để `ureq` ghi thẳng từng khung. Nếu để chunked, bộ mã hóa gom khoảng 8 KB rồi mới gửi một cục:
                // máy nhận dồn cục (burst) và không phát ra tiếng (đã đo bằng máy giả).
                .set("Content-Length", &data.len().to_string())
                .send(PacedReader::new(
                    data.clone(),
                    *chunk,
                    interval.0,
                    RealTicker::new(),
                )),
        };
        match result {
            Ok(response) | Err(ureq::Error::Status(_, response)) => Ok(response),
            Err(ureq::Error::Transport(error)) => Err(transport_error(&error)),
        }
    }

    /// Gửi, và nếu máy trả `401` (nonce hết hạn) thì lấy thử thách mới và gửi lại đúng một lần.
    fn send_with_retry(
        &self,
        agent: &ureq::Agent,
        request: &HttpRequest,
    ) -> PortResult<ureq::Response> {
        let response = self.send_once(agent, request)?;
        if response.status() != 401 {
            return Ok(response);
        }
        self.refresh_challenge()?;
        self.send_once(agent, request)
    }
}

impl Http for UreqHttp {
    fn send(&self, request: &HttpRequest) -> PortResult<HttpResponse> {
        let response = self.send_with_retry(&self.agent, request)?;
        let status = response.status();
        let mut body = Vec::new();
        response
            .into_reader()
            .take(1_048_576)
            .read_to_end(&mut body)
            .map_err(|error| {
                PortError::unavailable(format!("đọc phản hồi lỗi: {error}")).with_source(error)
            })?;
        Ok(HttpResponse { status, body })
    }
}

impl StreamOpener for UreqHttp {
    fn open(&self) -> PortResult<Box<dyn Read + Send>> {
        let request = HttpRequest {
            method: HttpMethod::Get,
            path: "/ISAPI/Event/notification/alertStream".to_string(),
            body: Body::Empty,
            timeout: DurationMs(0),
        };
        let response = self.send_with_retry(&self.stream_agent, &request)?;
        match response.status() {
            200 => Ok(response.into_reader()),
            401 | 403 => Err(PortError::rejected(
                "máy từ chối tài khoản khi mở alertStream",
            )),
            status => Err(PortError::unavailable(format!(
                "alertStream trả mã {status}"
            ))),
        }
    }
}

/// Đổi lỗi truyền của `ureq` sang `PortError`.
fn transport_error(error: &ureq::Transport) -> PortError {
    let text = error.to_string();
    if text.to_ascii_lowercase().contains("timed out") {
        PortError::timeout(format!("quá thời gian chờ máy chấm công: {text}"))
    } else {
        PortError::unavailable(format!("không liên lạc được máy chấm công: {text}"))
    }
}
