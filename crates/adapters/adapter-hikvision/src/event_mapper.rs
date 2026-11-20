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
