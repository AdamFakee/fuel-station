//! Phần dùng chung của hai bản HTTP: đại diện (agent), phân loại lỗi, mã băm id, đổi thời gian RFC 3339.

use std::time::Duration;

use station_core::{ErrorKind, PortError, Secret, TimeMs};

/// Cấu hình nối tới server.
#[derive(Debug, Clone)]
pub struct HttpSettings {
    /// Địa chỉ gốc, ví dụ `http://localhost:8080` (không có `/` cuối).
    pub base_url: String,
    /// Khóa API của trạm (gửi qua header `X-Api-Key`).
    pub api_key: Secret,
    /// Giới hạn thời gian mỗi lần gọi.
    pub timeout: Duration,
}

impl HttpSettings {
    /// Tạo cấu hình; bỏ `/` thừa ở cuối địa chỉ.
    #[must_use]
    pub fn new(base_url: &str, api_key: Secret) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key,
            timeout: Duration::from_secs(10),
        }
    }
}

pub(crate) fn agent(settings: &HttpSettings) -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(settings.timeout).build()
}

/// Phân loại lỗi HTTP: 5xx và mất mạng là tạm thời (thử lại), 4xx là bị từ chối hẳn.
pub(crate) fn classify(error: &ureq::Error, what: &str) -> PortError {
    match error {
        ureq::Error::Status(code, _) if *code >= 500 => {
            PortError::new(ErrorKind::Unavailable, format!("{what}: server lỗi {code}"))
        }
        ureq::Error::Status(code, _) => PortError::new(
            ErrorKind::Rejected,
            format!("{what}: server từ chối {code}"),
        ),
        ureq::Error::Transport(transport) => {
            let text = transport.to_string();
            let kind = if text.contains("timed out") || text.contains("timeout") {
                ErrorKind::Timeout
            } else {
                ErrorKind::Unavailable
            };
            PortError::new(kind, format!("{what}: {text}"))
        }
    }
}

/// Mã số ổn định từ chuỗi (FNV-1a 64 bit), luôn dương: dùng làm `PartyId` hay `CredentialId` từ uuid của server.
#[must_use]
pub fn stable_id(text: &str) -> i64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    i64::try_from(hash >> 1).unwrap_or(i64::MAX)
}

/// Đổi `2026-11-21T07:30:00Z` (hoặc có phần lẻ giây, hoặc múi giờ `+07:00`) thành mili giây epoch.
/// Trả `None` nếu sai định dạng hoặc trước 1970.
#[must_use]
pub fn parse_rfc3339(text: &str) -> Option<TimeMs> {
    let text = text.trim();
    let (date, rest) = text.split_once('T')?;
    let mut date_parts = date.split('-');
    let year: i64 = date_parts.next()?.parse().ok()?;
    let month: i64 = date_parts.next()?.parse().ok()?;
    let day: i64 = date_parts.next()?.parse().ok()?;

    // Tách phần giờ khỏi múi giờ.
    let (clock, offset_minutes) = if let Some(stripped) = rest.strip_suffix('Z') {
        (stripped, 0_i64)
    } else if let Some(position) = rest.rfind(['+', '-']) {
        let (clock, zone) = rest.split_at(position);
        let sign = if zone.starts_with('-') { -1 } else { 1 };
        let (hours, minutes) = zone[1..].split_once(':')?;
        (
            clock,
            sign * (hours.parse::<i64>().ok()? * 60 + minutes.parse::<i64>().ok()?),
        )
    } else {
        (rest, 0)
    };

    let (hms, fraction) = clock.split_once('.').unwrap_or((clock, ""));
    let mut clock_parts = hms.split(':');
    let hour: i64 = clock_parts.next()?.parse().ok()?;
    let minute: i64 = clock_parts.next()?.parse().ok()?;
    let second: i64 = clock_parts.next()?.parse().ok()?;
    let millis: i64 = if fraction.is_empty() {
        0
    } else {
        let digits: String = fraction.chars().take(3).collect();
        format!("{digits:0<3}").parse().ok()?
    };

    let days = days_from_civil(year, month, day);
    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second - offset_minutes * 60;
    let total = seconds.checked_mul(1000)?.checked_add(millis)?;
    u64::try_from(total).ok().map(TimeMs)
}

/// Số ngày từ 1970-01-01 (thuật toán civil-from-days của Howard Hinnant).
const fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Đổi mili giây epoch thành `2026-11-21T07:30:00Z`.
#[must_use]
pub fn format_rfc3339(time: TimeMs) -> String {
    let total_seconds = i64::try_from(time.0 / 1000).unwrap_or(i64::MAX);
    let days = total_seconds.div_euclid(86_400);
    let seconds_of_day = total_seconds.rem_euclid(86_400);

    // civil-from-days
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };

    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        seconds_of_day / 3600,
        (seconds_of_day % 3600) / 60,
        seconds_of_day % 60
    )
}
