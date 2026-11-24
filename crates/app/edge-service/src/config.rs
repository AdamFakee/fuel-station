//! Cấu hình cục bộ **tối thiểu**: địa chỉ server, mã trạm, token, thư mục dữ liệu. KHÔNG có trụ, cảm biến, cổng COM hay máy chấm công
//! (những thứ đó lấy từ server, xem `docs/07-local-data.md` mục 2.4).
//!
//! Định dạng: mỗi dòng `khóa = giá trị`, dòng bắt đầu bằng `#` là chú thích, dòng trống bỏ qua. Khóa lạ là lỗi (để bắt gõ nhầm).
//!
//! ```text
//! # edge.conf
//! server_url = https://cloud.example.com
//! station_id = TRAM-01
//! token      = bi-mat
//! data_dir   = C:\fuel-station\data
//! # tùy chọn:
//! max_limit_ml     = 500000   # lượng cài đặt mỗi lần mở khóa
//! step_interval_ms = 500      # nhịp điều phối
//! utc_offset_min   = 420      # múi giờ của máy chấm công
//! catalog_file     = C:\fuel-station\dev-catalog.json   # nguồn danh mục thay server (do dev-console sửa); không có thì dùng dữ liệu giả
//! cloud            = http   # http: nói chuyện với server thật (server_url, token là khóa API của trạm); mock (mặc định): dữ liệu giả
//! ```

use std::path::{Path, PathBuf};
use std::time::Duration;

use station_core::{DurationMs, Ml, Secret};
use thiserror::Error;

use crate::pump_controller::ControllerSettings;
use crate::wiring::ServiceSettings;

/// Lỗi cấu hình.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ConfigError {
    /// Không đọc được tệp.
    #[error("không đọc được tệp cấu hình {path}: {reason}")]
    Unreadable {
        /// Đường dẫn.
        path: String,
        /// Lý do.
        reason: String,
    },
    /// Dòng sai định dạng.
    #[error("dòng {line}: cần dạng `khóa = giá trị`, gặp {text:?}")]
    BadLine {
        /// Số dòng (từ 1).
        line: usize,
        /// Nội dung dòng.
        text: String,
    },
    /// Khóa không có trong danh sách.
    #[error("dòng {line}: khóa lạ {key:?}")]
    UnknownKey {
        /// Số dòng.
        line: usize,
        /// Khóa.
        key: String,
    },
    /// Thiếu khóa bắt buộc.
    #[error("thiếu khóa bắt buộc {0:?}")]
    Missing(&'static str),
    /// Giá trị số sai.
    #[error("khóa {key:?}: giá trị {value:?} không phải số hợp lệ")]
    BadNumber {
        /// Khóa.
        key: String,
        /// Giá trị.
        value: String,
    },
}

/// Tệp cấu hình mặc định khi chạy thật (cố định để dịch vụ, công cụ và script cài đặt luôn nhìn cùng một tệp).
///
/// - Windows: `%ProgramData%\FuelStation\edge.conf`
/// - Linux: `/etc/fuel-station/edge.conf`
///
/// `program_data` là giá trị của biến môi trường `ProgramData` (chỉ dùng trên Windows). Giữ khớp với
/// `tools/dev-console` (`ops::default_conf_path`) và thư mục `deploy/`.
#[must_use]
pub fn default_conf_path(program_data: Option<&str>) -> PathBuf {
    if cfg!(windows) {
        let base = program_data.filter(|v| !v.is_empty()).unwrap_or(r"C:\ProgramData");
        Path::new(base).join("FuelStation").join("edge.conf")
    } else {
        PathBuf::from("/etc/fuel-station/edge.conf")
    }
}

/// Chọn tệp cấu hình theo thứ tự: tham số dòng lệnh, biến môi trường `EDGE_CONF`, `edge.conf` ở thư mục hiện tại
/// (tiện khi dev), rồi tệp mặc định của máy ([`default_conf_path`]).
#[must_use]
pub fn resolve_conf_path(arg: Option<String>, env_conf: Option<String>, local_exists: bool, program_data: Option<&str>) -> PathBuf {
    if let Some(path) = arg.filter(|v| !v.is_empty()) {
        return PathBuf::from(path);
    }
    if let Some(path) = env_conf.filter(|v| !v.is_empty()) {
        return PathBuf::from(path);
    }
    if local_exists {
        return PathBuf::from("edge.conf");
    }
    default_conf_path(program_data)
}

/// Cấu hình cục bộ.
#[derive(Debug, Clone)]
pub struct EdgeConfig {
    /// Địa chỉ server.
    pub server_url: String,
    /// Mã trạm.
    pub station_id: String,
    /// Token xác thực với server (không bao giờ ghi log).
    pub token: Secret,
    /// Thư mục dữ liệu (chứa DB).
    pub data_dir: PathBuf,
    /// Lượng cài đặt mỗi lần mở khóa, mililít.
    pub max_limit_ml: u64,
    /// Nhịp điều phối, mili giây.
    pub step_interval_ms: u64,
    /// Chênh lệch múi giờ của máy chấm công so với UTC, phút.
    pub utc_offset_minutes: i32,
    /// Tệp danh mục thay cho server (xem `adapter-cloud-http::Catalog`). Không đặt thì dùng dữ liệu giả.
    pub catalog_file: Option<PathBuf>,
    /// Nói chuyện với server thật (`cloud = http`) thay vì dữ liệu giả.
    pub cloud_http: bool,
}

impl EdgeConfig {
    /// Đọc từ tệp.
    ///
    /// # Errors
    /// [`ConfigError`] nếu không đọc được hoặc nội dung sai.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let text = std::fs::read_to_string(path).map_err(|error| ConfigError::Unreadable {
            path: path.display().to_string(),
            reason: error.to_string(),
        })?;
        Self::parse(&text)
    }

    /// Đọc từ chuỗi.
    ///
    /// # Errors
    /// [`ConfigError`] nếu dòng sai, khóa lạ, thiếu khóa bắt buộc hoặc số sai.
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let mut server_url = None;
        let mut station_id = None;
        let mut token = None;
        let mut data_dir = None;
        let mut max_limit_ml = 500_000;
        let mut step_interval_ms = 500;
        let mut utc_offset_minutes = 420;
        let mut catalog_file = None;
        let mut cloud_http = false;

        for (index, raw) in text.lines().enumerate() {
            let line = index + 1;
            // Bỏ phần chú thích cuối dòng và khoảng trắng.
            let content = raw.split('#').next().unwrap_or_default().trim();
            if content.is_empty() {
                continue;
            }
            let Some((key, value)) = content.split_once('=') else {
                return Err(ConfigError::BadLine {
                    line,
                    text: raw.to_string(),
                });
            };
            let (key, value) = (key.trim(), value.trim());
            match key {
                "server_url" => server_url = Some(value.to_string()),
                "station_id" => station_id = Some(value.to_string()),
                "token" => token = Some(Secret::new(value)),
                "data_dir" => data_dir = Some(PathBuf::from(value)),
                "catalog_file" => catalog_file = Some(PathBuf::from(value)),
                "cloud" => {
                    cloud_http = match value {
                        "http" => true,
                        "mock" => false,
                        _ => {
                            return Err(ConfigError::BadNumber {
                                key: key.to_string(),
                                value: value.to_string(),
                            });
                        }
                    };
                }
                "max_limit_ml" => max_limit_ml = number(key, value)?,
                "step_interval_ms" => step_interval_ms = number(key, value)?,
                "utc_offset_min" => {
                    utc_offset_minutes = value.parse().map_err(|_| ConfigError::BadNumber {
                        key: key.to_string(),
                        value: value.to_string(),
                    })?;
                }
                other => {
                    return Err(ConfigError::UnknownKey {
                        line,
                        key: other.to_string(),
                    });
                }
            }
        }

        Ok(Self {
            server_url: server_url.ok_or(ConfigError::Missing("server_url"))?,
            station_id: station_id.ok_or(ConfigError::Missing("station_id"))?,
            token: token.ok_or(ConfigError::Missing("token"))?,
            data_dir: data_dir.ok_or(ConfigError::Missing("data_dir"))?,
            max_limit_ml,
            step_interval_ms,
            utc_offset_minutes,
            catalog_file,
            cloud_http,
        })
    }

    /// Thiết lập dịch vụ suy ra từ cấu hình (phần còn lại dùng mặc định).
    #[must_use]
    pub fn service_settings(&self) -> ServiceSettings {
        ServiceSettings {
            controller: ControllerSettings {
                limit: Ml(self.max_limit_ml),
                ..ControllerSettings::default()
            },
            ..ServiceSettings::default()
        }
    }

    /// Nhịp điều phối.
    #[must_use]
    pub const fn step_interval(&self) -> Duration {
        Duration::from_millis(self.step_interval_ms)
    }

    /// Nhịp điều phối dạng `DurationMs`.
    #[must_use]
    pub const fn step_interval_ms(&self) -> DurationMs {
        DurationMs(self.step_interval_ms)
    }
}

fn number(key: &str, value: &str) -> Result<u64, ConfigError> {
    value.parse().map_err(|_| ConfigError::BadNumber {
        key: key.to_string(),
        value: value.to_string(),
    })
}
