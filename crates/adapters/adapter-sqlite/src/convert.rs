//! Đổi giá trị giữa kiểu của lõi và kiểu cột SQLite (SQLite chỉ có số nguyên có dấu 64 bit và chuỗi).

use station_core::{
    CredentialStatus, Method, PartyKind, PartyStatus, PortError, PortResult, TimeMs,
};

use crate::error::unknown_value;

/// `TimeMs` sang cột INTEGER (mili giây). Lỗi nếu quá lớn so với số nguyên có dấu (không xảy ra với đồng hồ thật).
pub(crate) fn time_to_db(time: TimeMs) -> PortResult<i64> {
    i64::try_from(time.0)
        .map_err(|_| PortError::invalid_data(format!("thời gian quá lớn để lưu: {}", time.0)))
}

/// Cột INTEGER (mili giây) sang `TimeMs`. Số âm là dữ liệu hỏng.
pub(crate) fn time_from_db(value: i64) -> PortResult<TimeMs> {
    u64::try_from(value)
        .map(TimeMs)
        .map_err(|_| PortError::invalid_data(format!("thời gian âm trong DB: {value}")))
}

/// Số nguyên không dấu của lõi sang cột INTEGER.
pub(crate) fn u64_to_db(value: u64, what: &str) -> PortResult<i64> {
    i64::try_from(value).map_err(|_| PortError::invalid_data(format!("{what} quá lớn: {value}")))
}

/// Cột INTEGER sang số nguyên không dấu của lõi. Số âm là dữ liệu hỏng.
pub(crate) fn u64_from_db(value: i64, what: &str) -> PortResult<u64> {
    u64::try_from(value)
        .map_err(|_| PortError::invalid_data(format!("{what} âm trong DB: {value}")))
}

/// Cột INTEGER sang `u32`.
pub(crate) fn u32_from_db(value: i64, what: &str) -> PortResult<u32> {
    u32::try_from(value)
        .map_err(|_| PortError::invalid_data(format!("{what} ngoài khoảng trong DB: {value}")))
}

/// Mili giây sang giây (cột `valid_from`, `valid_to`, `updated_at` của danh mục lưu epoch giây).
pub(crate) fn millis_to_seconds(time: TimeMs) -> i64 {
    // Bão hòa thay vì lỗi: chỉ xảy ra với giá trị vô lý, và không đáng để làm hỏng cả lô.
    i64::try_from(time.0 / 1000).unwrap_or(i64::MAX)
}

// ---- tên trong DB <-> enum của lõi -------------------------------------------------------------

pub(crate) const fn method_text(method: Method) -> &'static str {
    match method {
        Method::Card => "card",
        Method::Face => "face",
        Method::Fingerprint => "fingerprint",
    }
}

pub(crate) fn method_from_text(text: &str) -> PortResult<Method> {
    match text {
        "card" => Ok(Method::Card),
        "face" => Ok(Method::Face),
        "fingerprint" => Ok(Method::Fingerprint),
        other => Err(unknown_value("credential.method", other)),
    }
}

pub(crate) const fn party_kind_text(kind: PartyKind) -> &'static str {
    match kind {
        PartyKind::Driver => "driver",
        PartyKind::Vehicle => "vehicle",
    }
}

pub(crate) fn party_kind_from_text(text: &str) -> PortResult<PartyKind> {
    match text {
        "driver" => Ok(PartyKind::Driver),
        "vehicle" => Ok(PartyKind::Vehicle),
        other => Err(unknown_value("party.kind", other)),
    }
}

pub(crate) const fn party_status_text(status: PartyStatus) -> &'static str {
    match status {
        PartyStatus::Active => "active",
        PartyStatus::Blocked => "blocked",
        PartyStatus::Inactive => "inactive",
    }
}

pub(crate) fn party_status_from_text(text: &str) -> PortResult<PartyStatus> {
    match text {
        "active" => Ok(PartyStatus::Active),
        "blocked" => Ok(PartyStatus::Blocked),
        "inactive" => Ok(PartyStatus::Inactive),
        other => Err(unknown_value("party.status", other)),
    }
}

pub(crate) const fn credential_status_text(status: CredentialStatus) -> &'static str {
    match status {
        CredentialStatus::Active => "active",
        CredentialStatus::Revoked => "revoked",
    }
}

pub(crate) fn credential_status_from_text(text: &str) -> PortResult<CredentialStatus> {
    match text {
        "active" => Ok(CredentialStatus::Active),
        "revoked" => Ok(CredentialStatus::Revoked),
        other => Err(unknown_value("credential.status", other)),
    }
}
