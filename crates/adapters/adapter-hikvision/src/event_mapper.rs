//! Dịch một sự kiện thô của máy chấm công (JSON từ `alertStream`) thành thứ lõi hiểu.
//!
//! Chỉ quan tâm sự kiện **xác thực** của bộ điều khiển truy cập (`eventType = AccessControllerEvent`, `majorEventType = 5`):
//!
//! | minor | Ý nghĩa | Kết quả |
//! |---|---|---|
//! | `0x01` | quẹt thẻ hợp lệ | [`Mapped::Identity`] kiểu `Card`, mã số = `cardNo` |
//! | `0x26` | vân tay khớp | [`Mapped::Identity`] kiểu `Fingerprint`, mã số = `employeeNo` |
//! | `0x4B` | khuôn mặt khớp | [`Mapped::Identity`] kiểu `Face`, mã số = `employeeNo` |
//! | `0x09`, `0x27`, `0x4C`, `0x31` | thẻ không quyền, vân tay hoặc mặt không khớp... | [`Mapped::DeviceRejected`] |
//! | còn lại (cửa mở, tamper...) | không phải xác thực | [`Mapped::Ignored`] |
//!
//! Máy **không** báo đó là tài xế hay xe: vai trò do `Directory` tra ra.

use serde_json::Value;
use station_core::{Credential, Method, PortError, PortResult};

/// Loại sự kiện xác thực của bộ điều khiển truy cập.
const MAJOR_EVENT: i64 = 5;
const MINOR_CARD_PASS: i64 = 0x01;
const MINOR_FINGERPRINT_PASS: i64 = 0x26;
const MINOR_FACE_PASS: i64 = 0x4B;
const MINOR_DEVICE_REJECTED: [i64; 4] = [0x09, 0x27, 0x4C, 0x31];

/// Kết quả dịch một sự kiện.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Mapped {
    /// Một credential được xuất trình và máy báo hợp lệ.
    Identity {
        /// Thứ được xuất trình.
        credential: Credential,
        /// Số thứ tự sự kiện (`serialNo`), để chống trùng.
        serial: Option<u64>,
        /// Giờ ghi trên sự kiện (nguyên văn), chỉ để ghi nhật ký.
        time: Option<String>,
    },
    /// Máy tự từ chối (không quyền, không khớp). Hiện chưa chuyển cho lõi.
    DeviceRejected,
    /// Không phải sự kiện xác thực.
    Ignored,
}

/// Dịch một sự kiện JSON.
///
/// # Errors
/// `InvalidData` nếu không phải JSON, hoặc là sự kiện xác thực thành công nhưng thiếu mã số.
pub(crate) fn map_event(json: &str) -> PortResult<Mapped> {
    let root: Value = serde_json::from_str(json)
        .map_err(|error| PortError::invalid_data(format!("sự kiện không phải JSON: {error}")))?;
    let Some(event) = root.get("AccessControllerEvent") else {
        return Ok(Mapped::Ignored);
    };
    if event.get("majorEventType").and_then(Value::as_i64) != Some(MAJOR_EVENT) {
        return Ok(Mapped::Ignored);
    }
    let Some(minor) = event.get("subEventType").and_then(Value::as_i64) else {
        return Ok(Mapped::Ignored);
    };

    let credential = match minor {
        MINOR_CARD_PASS => Credential {
            method: Method::Card,
            external_id: required_text(event, "cardNo", "thẻ")?,
        },
        MINOR_FINGERPRINT_PASS => Credential {
            method: Method::Fingerprint,
            external_id: employee_no(event, "vân tay")?,
        },
        MINOR_FACE_PASS => Credential {
            method: Method::Face,
            external_id: employee_no(event, "khuôn mặt")?,
        },
        other if MINOR_DEVICE_REJECTED.contains(&other) => return Ok(Mapped::DeviceRejected),
        _ => return Ok(Mapped::Ignored),
    };

    Ok(Mapped::Identity {
        credential,
        serial: event.get("serialNo").and_then(Value::as_u64),
        time: root
            .get("dateTime")
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

/// Một trường chuỗi bắt buộc, không rỗng.
fn required_text(event: &Value, field: &str, what: &str) -> PortResult<String> {
    event
        .get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
        .ok_or_else(|| PortError::invalid_data(format!("sự kiện {what} thiếu {field}")))
}

/// Mã nhân viên: `employeeNoString` (chuỗi), hoặc `employeeNo` (số) ở firmware cũ.
fn employee_no(event: &Value, what: &str) -> PortResult<String> {
    if let Ok(text) = required_text(event, "employeeNoString", what) {
        return Ok(text);
    }
    event
        .get("employeeNo")
        .and_then(Value::as_u64)
        .map(|number| number.to_string())
        .ok_or_else(|| PortError::invalid_data(format!("sự kiện {what} thiếu employeeNoString")))
}

/// Giờ ghi trên sự kiện của máy (`2026-11-20T16:41:10+08:00`) đổi sang mili giây Unix. `None` nếu không đúng dạng.
///
/// Giờ có kèm múi giờ nên so được tuyệt đối với đồng hồ của ta, miễn là đồng hồ của máy chạy đúng.
pub(crate) fn parse_device_time(text: &str) -> Option<i64> {
    let (date, rest) = text.split_once('T')?;
    let mut date_parts = date.split('-');
    let year: i64 = date_parts.next()?.parse().ok()?;
    let month: i64 = date_parts.next()?.parse().ok()?;
    let day: i64 = date_parts.next()?.parse().ok()?;

    // Tách phần giờ và múi giờ (`Z`, `+08:00`, `-05:00`).
    let (clock, offset_minutes) = if let Some(clock) = rest.strip_suffix('Z') {
        (clock, 0)
    } else {
        let sign_at = rest.rfind(['+', '-'])?;
        let (clock, zone) = rest.split_at(sign_at);
        let sign = if zone.starts_with('-') { -1 } else { 1 };
        let (hours, minutes) = zone[1..].split_once(':')?;
        (
            clock,
            sign * (hours.parse::<i64>().ok()? * 60 + minutes.parse::<i64>().ok()?),
        )
    };
    let mut clock_parts = clock.split(':');
    let hour: i64 = clock_parts.next()?.parse().ok()?;
    let minute: i64 = clock_parts.next()?.parse().ok()?;
    let second: i64 = clock_parts.next()?.split('.').next()?.parse().ok()?;
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }

    // Số ngày từ 1970-01-01 (thuật toán của Howard Hinnant).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let year_of_era = y - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;

    let seconds = days * 86_400 + hour * 3_600 + minute * 60 + second - offset_minutes * 60;
    Some(seconds * 1_000)
}
