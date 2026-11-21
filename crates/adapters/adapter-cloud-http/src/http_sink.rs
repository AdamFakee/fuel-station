//! `HttpCloudSink`: đẩy outbox lên server thật. Mỗi envelope thành một lần `POST` tới Edge API:
//!
//! - `sale.completed` thành phiên đổ `completed` (`POST /edge/v1/dispense-sessions`), chỉ gồm LÍT (không có tiền).
//! - `session.closed` thành phiên không bơm (`cancelled` hoặc `failed`), cùng đường trên.
//!
//! Khóa chống trùng là `edge_ref` = `envelope.id`: gửi lại cùng id thì server trả bản đã có (thành công).

use serde_json::{Value, json};
use station_core::{ErrorKind, PortError, PortResult, TimeMs};
use station_ports::cloud_sink::{CloudSink, Envelope};

use crate::http_common::{HttpSettings, agent, classify, format_rfc3339};

/// Nơi nhận dữ liệu đi, nói chuyện với server thật.
pub struct HttpCloudSink {
    settings: HttpSettings,
    agent: ureq::Agent,
}

impl HttpCloudSink {
    /// Tạo nơi nhận.
    #[must_use]
    pub fn new(settings: HttpSettings) -> Self {
        let agent = agent(&settings);
        Self { settings, agent }
    }

    fn post(&self, path: &str, body: &Value) -> PortResult<()> {
        self.agent
            .post(&format!("{}{path}", self.settings.base_url))
            .set("X-Api-Key", self.settings.api_key.expose())
            .set("Content-Type", "application/json")
            .send_string(&body.to_string())
            .map(|_| ())
            .map_err(|error| classify(&error, "gửi dữ liệu"))
    }

    /// Báo cho server biết trạm còn sống: số dòng chờ gửi, phiên bản chương trình, lỗi gần nhất (nếu có).
    ///
    /// # Errors
    /// Lỗi mạng hoặc server từ chối (xem phân loại ở `classify`).
    pub fn heartbeat(
        &self,
        pending_queue: usize,
        agent_version: &str,
        last_error: Option<&str>,
    ) -> PortResult<()> {
        self.post(
            "/edge/v1/heartbeat",
            &json!({"pending_queue": pending_queue, "agent_version": agent_version, "last_error": last_error}),
        )
    }

    /// Đổi một envelope thành (đường dẫn, nội dung) gửi lên server. Chủ đề lạ là `Rejected`.
    ///
    /// # Errors
    /// `Rejected` khi chủ đề lạ; `InvalidData` khi payload thiếu trường.
    pub fn to_request(envelope: &Envelope) -> PortResult<(&'static str, Value)> {
        let payload: Value = serde_json::from_str(&envelope.payload).map_err(|error| {
            PortError::new(ErrorKind::InvalidData, format!("payload hỏng: {error}"))
        })?;
        match envelope.topic.as_str() {
            "sale.completed" => Ok(("/edge/v1/dispense-sessions", sale_body(envelope, &payload)?)),
            "session.closed" => Ok((
                "/edge/v1/dispense-sessions",
                closed_body(envelope, &payload)?,
            )),
            other => Err(PortError::new(
                ErrorKind::Rejected,
                format!("chủ đề {other:?} chưa hỗ trợ gửi lên server"),
            )),
        }
    }
}

impl CloudSink for HttpCloudSink {
    fn publish(&self, envelope: &Envelope) -> PortResult<()> {
        let (path, body) = Self::to_request(envelope)?;
        self.post(path, &body)
    }
}

fn number(payload: &Value, key: &str) -> PortResult<i64> {
    payload
        .get(key)
        .and_then(Value::as_i64)
        .ok_or_else(|| PortError::new(ErrorKind::InvalidData, format!("payload thiếu {key}")))
}

fn time_text(payload: &Value, key: &str) -> Option<String> {
    payload
        .get(key)
        .and_then(Value::as_u64)
        .map(|ms| format_rfc3339(TimeMs(ms)))
}

/// Các trường chung: trụ, xe, tài xế (theo mã vì Edge không biết uuid của server).
fn common_fields(payload: &Value) -> PortResult<serde_json::Map<String, Value>> {
    let mut body = serde_json::Map::new();
    body.insert("edge_pump_id".into(), json!(number(payload, "pump_id")?));
    for (from, to) in [
        ("vehicle_code", "vehicle_code"),
        ("plate", "vehicle_plate"),
        ("driver_code", "driver_code"),
        ("driver_name", "driver_name"),
    ] {
        if let Some(value) = payload
            .get(from)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
        {
            body.insert(to.into(), json!(value));
        }
    }
    Ok(body)
}

fn sale_body(envelope: &Envelope, payload: &Value) -> PortResult<Value> {
    let mut body = common_fields(payload)?;
    body.insert("edge_ref".into(), json!(envelope.id));
    body.insert("dispensed_ml".into(), json!(number(payload, "pumped_ml")?));
    body.insert("edge_state".into(), json!("completed"));
    body.insert("status".into(), json!("completed"));
    if let Some(serial) = payload.get("sensor_serial").and_then(Value::as_i64) {
        body.insert("sensor_serial".into(), json!(serial));
    }
    if let Some(seq) = payload.get("sale_seq").and_then(Value::as_i64) {
        body.insert("sale_seq".into(), json!(seq));
    }
    if let Some(total) = payload.get("total_ml").and_then(Value::as_i64) {
        body.insert("pump_total_ml".into(), json!(total));
    }
    for (from, to) in [
        ("started_at_ms", "started_at"),
        ("finished_at_ms", "finished_at"),
    ] {
        if let Some(text) = time_text(payload, from) {
            body.insert(to.into(), json!(text));
        }
    }
    Ok(Value::Object(body))
}

fn closed_body(envelope: &Envelope, payload: &Value) -> PortResult<Value> {
    let state = payload
        .get("state")
        .and_then(Value::as_str)
        .unwrap_or("cancelled");
    // enable_failed là lỗi (mở khóa thất bại); hết giờ chờ và hủy là phiên bị hủy, không bơm.
    let (edge_state, status) = match state {
        "enable_failed" => ("enable_failed", "failed"),
        "timed_out" => ("timed_out", "cancelled"),
        _ => ("cancelled", "cancelled"),
    };
    let mut body = common_fields(payload)?;
    body.insert("edge_ref".into(), json!(envelope.id));
    body.insert("dispensed_ml".into(), json!(0));
    body.insert("edge_state".into(), json!(edge_state));
    body.insert("status".into(), json!(status));
    if let Some(text) = time_text(payload, "closed_at_ms") {
        body.insert("finished_at".into(), json!(text));
    }
    Ok(Value::Object(body))
}
