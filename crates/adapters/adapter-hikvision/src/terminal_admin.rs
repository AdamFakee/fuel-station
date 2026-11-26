//! Cài `TerminalAdmin`: thêm, sửa, xóa người, thẻ, mặt trên máy chấm công bằng ISAPI JSON.
//!
//! | Lệnh | Yêu cầu |
//! |---|---|
//! | `UpsertPerson` | `PUT /ISAPI/AccessControl/UserInfo/SetUp?format=json` (thêm nếu chưa có, sửa nếu đã có theo `employeeNo`) |
//! | `DeletePerson` | `PUT /ISAPI/AccessControl/UserInfo/Delete?format=json` |
//! | `UpsertCard` | `PUT /ISAPI/AccessControl/CardInfo/SetUp?format=json` |
//! | `DeleteCard` | `PUT /ISAPI/AccessControl/CardInfo/Delete?format=json` |
//! | `DeleteAllCards` | `PUT /ISAPI/AccessControl/CardInfo/SetUp?format=json`, thân `{"CardInfo":{"employeeNo":...,"deleteCard":true}}` (xóa hết thẻ của người, không xóa người) |
//! | `UpsertFace` | `PUT /ISAPI/Intelligent/FDLib/FDSetUp?format=json` (multipart: JSON + ảnh) |
//! | `DeleteFace` | `PUT /ISAPI/Intelligent/FDLib/FDSearch/Delete?format=json&FDID=1&faceLibType=blackFD` |
//!
//! Xóa dùng thời gian chờ 60 giây (máy xử lý chậm), các lệnh khác 15 giây.
//! Thêm hoặc sửa là upsert, xóa thứ không còn là thành công: làm lại nhiều lần không hại, nên thử lại an toàn.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Value, json};
use station_core::{DurationMs, PortError, PortResult, TerminalId, TimeMs};
use station_ports::master_data_source::FaceSource;
use station_ports::terminal_admin::{TerminalAdmin, TerminalCommand};

use crate::http::{Body, Http, HttpMethod, HttpRequest, HttpResponse};

/// Thời gian chờ lệnh thường.
const NORMAL_TIMEOUT: DurationMs = DurationMs(15_000);
/// Thời gian chờ lệnh xóa.
const DELETE_TIMEOUT: DurationMs = DurationMs(60_000);
/// Thư viện khuôn mặt mặc định của máy.
const FACE_LIBRARY: &str = "FDID=1&faceLibType=blackFD";
const MULTIPART_BOUNDARY: &str = "----fuel-station-face-boundary";

/// Lấy ảnh mặt từ nguồn (URL hoặc dữ liệu có sẵn).
pub trait ImageFetcher: Send + Sync {
    /// Trả dữ liệu ảnh JPEG.
    ///
    /// # Errors
    /// `Unavailable` nếu không tải được; `InvalidData` nếu không phải ảnh dùng được.
    fn fetch(&self, source: &FaceSource) -> PortResult<Vec<u8>>;
}

/// Bản tải ảnh thật:
/// - `Bytes`: dùng luôn;
/// - `Url` bắt đầu bằng `file:` (ví dụ `file:C:\\anh\\tuan.jpg` hoặc `file:///C:/anh/tuan.jpg`): đọc tệp trên đĩa (ảnh do công cụ dev chọn, không qua server);
/// - `Url` khác: tải bằng HTTP GET (không xác thực).
pub struct UreqImageFetcher;

impl ImageFetcher for UreqImageFetcher {
    fn fetch(&self, source: &FaceSource) -> PortResult<Vec<u8>> {
        use std::io::Read;
        match source {
            FaceSource::Bytes(bytes) => Ok(bytes.clone()),
            FaceSource::Url(url) if url.starts_with("file:") => read_local_image(url),
            FaceSource::Url(url) => {
                let response = ureq::get(url)
                    .timeout(std::time::Duration::from_secs(20))
                    .call()
                    .map_err(|error| {
                        PortError::unavailable(format!("không tải được ảnh {url}: {error}"))
                    })?;
                let mut data = Vec::new();
                response
                    .into_reader()
                    .take(8 * 1024 * 1024)
                    .read_to_end(&mut data)
                    .map_err(|error| {
                        PortError::unavailable(format!("đọc ảnh {url} lỗi: {error}"))
                    })?;
                Ok(data)
            }
        }
    }
}

/// Giới hạn kích thước ảnh đọc từ đĩa (cùng giới hạn với ảnh tải qua HTTP).
const MAX_IMAGE_BYTES: u64 = 8 * 1024 * 1024;

/// Đường dẫn tệp trong một URL `file:` (chấp nhận `file:C:\\x.jpg`, `file:///C:/x.jpg` và `file:/home/x.jpg`).
pub(crate) fn local_path(url: &str) -> std::path::PathBuf {
    let rest = url.strip_prefix("file:").unwrap_or(url);
    let rest = rest.strip_prefix("//").unwrap_or(rest);
    // `file:///C:/x` còn lại `/C:/x`: bỏ dấu gạch đầu khi sau nó là ổ đĩa kiểu Windows.
    let bytes = rest.as_bytes();
    let windows_drive = bytes.first() == Some(&b'/') && bytes.get(2) == Some(&b':');
    std::path::PathBuf::from(if windows_drive {
        rest.get(1..).unwrap_or(rest)
    } else {
        rest
    })
}

fn read_local_image(url: &str) -> PortResult<Vec<u8>> {
    use std::io::Read;
    let path = local_path(url);
    let file = std::fs::File::open(&path).map_err(|error| {
        PortError::unavailable(format!("không mở được ảnh {}: {error}", path.display()))
    })?;
    let mut data = Vec::new();
    file.take(MAX_IMAGE_BYTES + 1)
        .read_to_end(&mut data)
        .map_err(|error| {
            PortError::unavailable(format!("đọc ảnh {} lỗi: {error}", path.display()))
        })?;
    if u64::try_from(data.len()).unwrap_or(u64::MAX) > MAX_IMAGE_BYTES {
        return Err(PortError::invalid_data(format!(
            "ảnh {} lớn hơn 8 MB",
            path.display()
        )));
    }
    if data.is_empty() {
        return Err(PortError::invalid_data(format!(
            "ảnh {} rỗng",
            path.display()
        )));
    }
    Ok(data)
}

/// Quản trị nhiều máy chấm công: mỗi `TerminalId` một kết nối HTTP.
pub struct HikvisionTerminalAdmin {
    terminals: HashMap<TerminalId, Arc<dyn Http>>,
    images: Arc<dyn ImageFetcher>,
    /// Chênh lệch múi giờ của máy so với UTC, tính bằng phút (Việt Nam: 420). Máy chấm công dùng giờ địa phương của chính nó.
    utc_offset_minutes: i32,
}

impl HikvisionTerminalAdmin {
    /// `terminals`: kết nối tới từng máy. `utc_offset_minutes`: múi giờ của máy (420 cho giờ Việt Nam).
    pub fn new(
        terminals: HashMap<TerminalId, Arc<dyn Http>>,
        images: Arc<dyn ImageFetcher>,
        utc_offset_minutes: i32,
    ) -> Self {
        Self {
            terminals,
            images,
            utc_offset_minutes,
        }
    }
}

impl TerminalAdmin for HikvisionTerminalAdmin {
    fn apply(&self, terminal: &TerminalId, command: &TerminalCommand) -> PortResult<()> {
        let http = self.terminals.get(terminal).ok_or_else(|| {
            // Tạm thời: máy vừa kéo về mà đường quản trị chưa được dựng lại. Coi là lỗi hẳn thì mọi người của máy đó
            // bị đánh `dead` và không được đẩy lại.
            PortError::unavailable(format!(
                "chưa có kết nối tới máy chấm công {}",
                terminal.as_str()
            ))
        })?;
        let request = self.build_request(command)?;
        let response = http.send(&request)?;
        check_response(command, &response)
    }
}

impl HikvisionTerminalAdmin {
    /// Dựng yêu cầu ISAPI cho một lệnh.
    pub(crate) fn build_request(&self, command: &TerminalCommand) -> PortResult<HttpRequest> {
        match command {
            TerminalCommand::UpsertPerson {
                employee_no,
                name,
                valid_from,
                valid_to,
            } => Ok(json_put(
                "/ISAPI/AccessControl/UserInfo/SetUp?format=json",
                &person_json(
                    employee_no,
                    name,
                    *valid_from,
                    *valid_to,
                    self.utc_offset_minutes,
                ),
                NORMAL_TIMEOUT,
            )),
            TerminalCommand::DeletePerson { employee_no } => Ok(json_put(
                "/ISAPI/AccessControl/UserInfo/Delete?format=json",
                &json!({ "UserInfoDelCond": { "EmployeeNoList": [{ "employeeNo": employee_no }] } }),
                DELETE_TIMEOUT,
            )),
            TerminalCommand::UpsertCard {
                employee_no,
                card_no,
            } => Ok(json_put(
                "/ISAPI/AccessControl/CardInfo/SetUp?format=json",
                &json!({ "CardInfo": { "employeeNo": employee_no, "cardNo": card_no, "cardType": "normalCard" } }),
                NORMAL_TIMEOUT,
            )),
            TerminalCommand::DeleteCard { card_no } => Ok(json_put(
                "/ISAPI/AccessControl/CardInfo/Delete?format=json",
                &json!({ "CardInfoDelCond": { "CardNoList": [{ "cardNo": card_no }] } }),
                DELETE_TIMEOUT,
            )),
            // Xóa HẾT thẻ của một người (tài liệu ISAPI Person-Based Access Control, A.40): đặt `employeeNo` và `deleteCard: true`, KHÔNG đặt `cardNo`.
            // Máy trả thành công dù người không tồn tại hoặc không có thẻ; chỉ xóa thẻ, không xóa người.
            TerminalCommand::DeleteAllCards { employee_no } => Ok(json_put(
                "/ISAPI/AccessControl/CardInfo/SetUp?format=json",
                &json!({ "CardInfo": { "employeeNo": employee_no, "deleteCard": true } }),
                DELETE_TIMEOUT,
            )),
            TerminalCommand::UpsertFace { employee_no, image } => {
                let jpeg = self.images.fetch(image)?;
                Ok(HttpRequest {
                    method: HttpMethod::Put,
                    path: "/ISAPI/Intelligent/FDLib/FDSetUp?format=json".to_string(),
                    body: face_multipart(employee_no, &jpeg),
                    timeout: DELETE_TIMEOUT,
                })
            }
            TerminalCommand::DeleteFace { employee_no } => Ok(json_put(
                &format!("/ISAPI/Intelligent/FDLib/FDSearch/Delete?format=json&{FACE_LIBRARY}"),
                &json!({ "FPID": [{ "value": employee_no }] }),
                DELETE_TIMEOUT,
            )),
        }
    }
}

fn json_put(path: &str, body: &Value, timeout: DurationMs) -> HttpRequest {
    HttpRequest {
        method: HttpMethod::Put,
        path: path.to_string(),
        body: Body::Bytes {
            content_type: "application/json".to_string(),
            data: body.to_string().into_bytes(),
        },
        timeout,
    }
}

/// JSON người: hiệu lực, quyền cửa. Không có hiệu lực nào thì `enable = false` (vĩnh viễn).
fn person_json(
    employee_no: &str,
    name: &str,
    valid_from: Option<TimeMs>,
    valid_to: Option<TimeMs>,
    utc_offset_minutes: i32,
) -> Value {
    let limited = valid_from.is_some() || valid_to.is_some();
    // Máy đòi cả hai đầu; thiếu đầu nào thì dùng biên rộng nhất máy cho phép (2000 đến 2037; máy từ chối mốc 1970, đã kiểm chứng trên DS-K1T342MFWX-E1).
    let begin = valid_from.map_or_else(
        || "2000-01-01T00:00:00".to_string(),
        |t| local_time(t, utc_offset_minutes),
    );
    let end = valid_to.map_or_else(
        || "2037-12-31T23:59:59".to_string(),
        |t| local_time(t, utc_offset_minutes),
    );
    json!({
        "UserInfo": {
            "employeeNo": employee_no,
            "name": name,
            "userType": "normal",
            "Valid": { "enable": limited, "beginTime": begin, "endTime": end },
            "doorRight": "1",
            "RightPlan": [{ "doorNo": 1, "planTemplateNo": "1" }]
        }
    })
}

/// Đổi mốc thời gian (mili giây Unix) sang giờ địa phương của máy, dạng `YYYY-MM-DDTHH:MM:SS`.
pub(crate) fn local_time(time: TimeMs, utc_offset_minutes: i32) -> String {
    let seconds = i64::try_from(time.0 / 1000).unwrap_or(i64::MAX / 2);
    let local = seconds.saturating_add(i64::from(utc_offset_minutes) * 60);
    let days = local.div_euclid(86_400);
    let secs_of_day = local.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}",
        secs_of_day / 3600,
        (secs_of_day % 3600) / 60,
        secs_of_day % 60
    )
}

/// Số ngày kể từ 1970-01-01 sang (năm, tháng, ngày) theo lịch Gregorian (thuật toán của Howard Hinnant).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = if month_part < 10 {
        month_part + 3
    } else {
        month_part - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Thân multipart cho `FDSetUp`: phần `FaceDataRecord` (JSON) và phần `FaceImage` (JPEG).
fn face_multipart(employee_no: &str, jpeg: &[u8]) -> Body {
    let record = json!({ "faceLibType": "blackFD", "FDID": "1", "FPID": employee_no }).to_string();
    let mut data = Vec::new();
    data.extend_from_slice(
        format!(
            "--{MULTIPART_BOUNDARY}\r\nContent-Disposition: form-data; name=\"FaceDataRecord\"\r\nContent-Type: application/json\r\n\r\n{record}\r\n--{MULTIPART_BOUNDARY}\r\nContent-Disposition: form-data; name=\"FaceImage\"; filename=\"{employee_no}.jpg\"\r\nContent-Type: image/jpeg\r\n\r\n"
        )
        .as_bytes(),
    );
    data.extend_from_slice(jpeg);
    data.extend_from_slice(format!("\r\n--{MULTIPART_BOUNDARY}--\r\n").as_bytes());
    Body::Bytes {
        content_type: format!("multipart/form-data; boundary={MULTIPART_BOUNDARY}"),
        data,
    }
}

/// Diễn giải mã lỗi của máy (`subStatusCode`) cho người vận hành. Chỉ liệt kê mã đã gặp trên máy thật.
fn rejection_hint(sub_status: &str) -> Option<&'static str> {
    (sub_status == "SubpicAnalysisModelingError").then_some(
        "máy không dựng được khuôn mặt từ ảnh (không có mặt hoặc mặt không rõ), cần đổi ảnh khác trên admin",
    )
}

/// Phân loại phản hồi: HTTP 5xx tạm thời, 4xx bị từ chối; HTTP 200 mà `statusCode` khác 1 cũng là từ chối.
fn check_response(command: &TerminalCommand, response: &HttpResponse) -> PortResult<()> {
    match response.status {
        200..=299 => {}
        500..=599 => {
            return Err(PortError::unavailable(format!(
                "máy chấm công lỗi {} khi thực hiện {command:?}",
                response.status
            )));
        }
        // Sai hoặc bị khoá mật khẩu: lỗi của CẢ MÁY, không phải của lệnh. Người gọi phải dừng với máy này; gửi tiếp
        // từng lệnh sẽ làm máy khoá tài khoản (Hikvision khoá sau vài lần đăng nhập sai).
        401 | 403 => {
            return Err(PortError::unauthorized(format!(
                "máy chấm công từ chối tài khoản (HTTP {}) khi thực hiện {command:?}",
                response.status
            )));
        }
        status => {
            // Máy giải thích lý do trong thân phản hồi (`errorMsg`); đưa vào thông báo để khỏi phải đoán.
            let reason = serde_json::from_slice::<Value>(&response.body)
                .ok()
                .and_then(|body| {
                    let sub = body
                        .get("subStatusCode")
                        .and_then(Value::as_str)?
                        .to_string();
                    let msg = body.get("errorMsg").and_then(Value::as_str).unwrap_or("");
                    let hint = rejection_hint(&sub).map_or_else(String::new, |h| format!(": {h}"));
                    Some(format!(" ({sub}: {msg}){hint}"))
                })
                .unwrap_or_default();
            return Err(PortError::rejected(format!(
                "máy chấm công từ chối {command:?}: HTTP {status}{reason}"
            )));
        }
    }
    // Phản hồi chuẩn: {"statusCode":1,"statusString":"OK",...}. Không đọc được thì coi như thành công theo HTTP.
    let Ok(body) = serde_json::from_slice::<Value>(&response.body) else {
        return Ok(());
    };
    match body.get("statusCode").and_then(Value::as_i64) {
        Some(1) | None => Ok(()),
        Some(code) => {
            let text = body
                .get("statusString")
                .and_then(Value::as_str)
                .unwrap_or("");
            Err(PortError::rejected(format!(
                "máy chấm công báo lỗi {code} ({text}) khi thực hiện {command:?}"
            )))
        }
    }
}
