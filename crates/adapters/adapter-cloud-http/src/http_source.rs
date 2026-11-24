//! `HttpMasterData`: kéo thay đổi danh mục từ server thật (`GET /edge/v1/catalog/changes`) và đổi sang `Change`.
//!
//! Cursor của server là số thứ tự (`seq`), ta giữ nguyên làm chuỗi mờ. Id số dùng trong Edge (`PartyId`, `CredentialId`) suy ra ổn định
//! từ uuid của server ([`stable_id`]); số trụ (`PumpId`) là `edge_pump_id` của server.

use serde::Deserialize;
use serde_json::Value;
use station_core::{
    CredentialId, CredentialStatus, ErrorKind, Method, PartyId, PartyKind, PartyStatus, Person,
    PortError, PortResult, PumpId, Secret, SensorSerial, TerminalId,
};
use station_ports::master_data_source::{
    Change, CredentialRecord, Cursor, FaceRecord, FaceSource, GoneKind, MasterDataSource,
    PartyRecord, PullBatch, PumpRecord, SensorRecord, TerminalRecord,
};

use crate::http_common::{HttpSettings, agent, classify, parse_rfc3339, stable_id};

/// Số thay đổi xin mỗi lần kéo.
const PAGE_LIMIT: u32 = 200;

#[derive(Debug, Deserialize)]
struct ChangesResponse {
    changes: Vec<ChangeItem>,
    next_cursor: i64,
    has_more: bool,
}

#[derive(Debug, Deserialize)]
struct ChangeItem {
    entity_type: String,
    entity_id: String,
    version: u64,
    deleted: bool,
    data: Option<Value>,
}

/// Nguồn danh mục từ server thật.
pub struct HttpMasterData {
    settings: HttpSettings,
    agent: ureq::Agent,
}

impl HttpMasterData {
    /// Tạo nguồn kéo từ server.
    #[must_use]
    pub fn new(settings: HttpSettings) -> Self {
        let agent = agent(&settings);
        Self { settings, agent }
    }

    fn get(&self, path: &str) -> Result<ureq::Response, Box<ureq::Error>> {
        self.agent
            .get(&format!("{}{path}", self.settings.base_url))
            .set("X-Api-Key", self.settings.api_key.expose())
            .call()
            .map_err(Box::new)
    }

    /// Tải ảnh mặt về (server cần khóa API nên adapter phải tự tải, không giao cho nơi khác).
    fn download_face(&self, file_id: &str) -> PortResult<Vec<u8>> {
        let response = self
            .get(&format!("/edge/v1/files/{file_id}"))
            .map_err(|error| classify(&error, "tải ảnh mặt"))?;
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut response.into_reader(), &mut bytes).map_err(|error| {
            PortError::new(ErrorKind::Unavailable, format!("đọc ảnh mặt: {error}"))
        })?;
        Ok(bytes)
    }
}

impl MasterDataSource for HttpMasterData {
    fn pull(&self, since: Option<&Cursor>) -> PortResult<PullBatch> {
        let cursor = since.map_or("0", |cursor| cursor.0.as_str());
        let response = self
            .get(&format!(
                "/edge/v1/catalog/changes?cursor={cursor}&limit={PAGE_LIMIT}"
            ))
            .map_err(|error| classify(&error, "kéo danh mục"))?;
        let text = response.into_string().map_err(|error| {
            PortError::new(ErrorKind::Unavailable, format!("đọc danh mục: {error}"))
        })?;
        let parsed: ChangesResponse = serde_json::from_str(&text).map_err(|error| {
            PortError::new(
                ErrorKind::InvalidData,
                format!("danh mục sai định dạng: {error}"),
            )
        })?;

        let mut changes = Vec::new();
        for item in &parsed.changes {
            changes.extend(map_change(item, &|file_id| self.download_face(file_id))?);
        }
        // Edge cần người đứng trước thẻ của họ, trụ trước cảm biến và máy chấm công.
        changes.sort_by_key(change_rank);
        Ok(PullBatch {
            changes,
            next_cursor: Cursor(parsed.next_cursor.to_string()),
            has_more: parsed.has_more,
        })
    }
}

const fn change_rank(change: &Change) -> u8 {
    match change {
        Change::Pump(_) => 0,
        Change::Sensor(_) => 1,
        Change::Terminal(_) => 2,
        Change::Party(_) => 3,
        Change::Credential(_) => 4,
        Change::Face(_) => 5,
        Change::Removed(_) => 6,
        Change::Gone { .. } => 7,
    }
}

fn text<'a>(data: &'a Value, key: &str) -> Option<&'a str> {
    data.get(key).and_then(Value::as_str)
}

fn invalid(what: &str) -> PortError {
    PortError::new(ErrorKind::InvalidData, format!("danh mục thiếu {what}"))
}

/// Đổi một thay đổi của server sang các `Change` (rỗng nghĩa là bỏ qua: thay đổi của trạm khác, hoặc xóa mà không biết id số).
/// Thẻ mặt có ảnh sinh thêm một `Change::Face`.
fn map_change(
    item: &ChangeItem,
    download_face: &dyn Fn(&str) -> PortResult<Vec<u8>>,
) -> PortResult<Vec<Change>> {
    // Bản ghi bị xóa: server chỉ nhắc lại mã của nó. Trạm gỡ nó khỏi máy chấm công (người, xe, thẻ) hoặc khỏi cấu hình (trụ...).
    if item.deleted {
        let kind = match item.entity_type.as_str() {
            "driver" | "vehicle" => Some(GoneKind::Party),
            "credential" => Some(GoneKind::Credential),
            "pump" => Some(GoneKind::Pump),
            "pump_sensor" => Some(GoneKind::Sensor),
            "access_terminal" => Some(GoneKind::Terminal),
            _ => None,
        };
        return Ok(kind
            .map(|kind| Change::Gone {
                kind,
                cloud_id: item.entity_id.clone(),
                version: item.version,
            })
            .into_iter()
            .collect());
    }
    // Thay đổi không có dữ liệu mà không phải xóa là của trạm khác (server lọc theo trạm): bỏ qua.
    let Some(data) = item.data.as_ref().filter(|_| !item.deleted) else {
        return Ok(Vec::new());
    };
    let version = item.version;
    let cloud_id = item.entity_id.clone();

    match item.entity_type.as_str() {
        "pump" => {
            let number = data
                .get("edge_pump_id")
                .and_then(Value::as_i64)
                .ok_or_else(|| invalid("edge_pump_id"))?;
            Ok(vec![Change::Pump(PumpRecord {
                id: PumpId(number),
                name: text(data, "name").unwrap_or_default().to_string(),
                note: None,
                enabled: data.get("enabled").and_then(Value::as_bool).unwrap_or(true),
                cloud_id,
                version,
            })])
        }
        "pump_sensor" => {
            let number = data
                .get("edge_pump_id")
                .and_then(Value::as_i64)
                .ok_or_else(|| invalid("edge_pump_id"))?;
            let serial = data
                .get("serial")
                .and_then(Value::as_u64)
                .ok_or_else(|| invalid("serial"))?;
            let baud = data.get("baud").and_then(Value::as_u64).unwrap_or(9600);
            Ok(vec![Change::Sensor(SensorRecord {
                serial: SensorSerial(u32::try_from(serial).map_err(|_| invalid("serial hợp lệ"))?),
                pump_id: PumpId(number),
                com_port: text(data, "com_port")
                    .ok_or_else(|| invalid("com_port"))?
                    .trim()
                    .to_string(),
                baud: u32::try_from(baud).map_err(|_| invalid("baud hợp lệ"))?,
                cloud_id,
                version,
            })])
        }
        "access_terminal" => {
            let number = data
                .get("edge_pump_id")
                .and_then(Value::as_i64)
                .ok_or_else(|| invalid("edge_pump_id"))?;
            Ok(vec![Change::Terminal(TerminalRecord {
                id: TerminalId::new(
                    text(data, "terminal_code").ok_or_else(|| invalid("terminal_code"))?,
                ),
                pump_id: PumpId(number),
                host: text(data, "host")
                    .ok_or_else(|| invalid("host"))?
                    .trim()
                    .to_string(),
                port: u32::try_from(data.get("port").and_then(Value::as_u64).unwrap_or(80))
                    .unwrap_or(80),
                https: data.get("https").and_then(Value::as_bool).unwrap_or(false),
                username: text(data, "username").unwrap_or("admin").to_string(),
                password: Secret::new(text(data, "password").unwrap_or_default()),
                cloud_id,
                version,
            })])
        }
        "vehicle" | "driver" => {
            let is_vehicle = item.entity_type == "vehicle";
            let status = match text(data, "status").unwrap_or("active") {
                "active" => PartyStatus::Active,
                "inactive" => PartyStatus::Inactive,
                // Xe "banned", tài xế "blocked" đều là bị cấm.
                _ => PartyStatus::Blocked,
            };
            let plate = text(data, "plate").map(str::to_string);
            let name = if is_vehicle {
                plate.clone().unwrap_or_default()
            } else {
                text(data, "full_name").unwrap_or_default().to_string()
            };
            Ok(vec![Change::Party(PartyRecord {
                person: Person {
                    id: PartyId(stable_id(&cloud_id)),
                    kind: if is_vehicle {
                        PartyKind::Vehicle
                    } else {
                        PartyKind::Driver
                    },
                    code: text(data, "code")
                        .ok_or_else(|| invalid("code"))?
                        .to_string(),
                    name,
                    status,
                    valid_from: text(data, "valid_from").and_then(parse_rfc3339),
                    valid_to: text(data, "valid_to").and_then(parse_rfc3339),
                    allowed_here: data
                        .get("allowed_here")
                        .and_then(Value::as_bool)
                        .unwrap_or(true),
                },
                plate,
                cloud_id,
                version,
            })])
        }
        "credential" => {
            let owner = text(data, "vehicle_id")
                .or_else(|| text(data, "driver_id"))
                .ok_or_else(|| invalid("chủ thẻ"))?;
            let method = match text(data, "method") {
                Some("card") => Method::Card,
                Some("face") => Method::Face,
                Some("fingerprint") => Method::Fingerprint,
                _ => return Err(invalid("method hợp lệ")),
            };
            let record = CredentialRecord {
                id: CredentialId(stable_id(&cloud_id)),
                party_id: PartyId(stable_id(owner)),
                method,
                external_id: text(data, "external_id").unwrap_or_default().to_string(),
                status: if text(data, "status") == Some("active") {
                    CredentialStatus::Active
                } else {
                    CredentialStatus::Revoked
                },
                cloud_id,
                version,
            };
            let mut changes = vec![Change::Credential(record)];
            // Thẻ mặt đã thu hồi thì không cần ảnh (ảnh có thể đã bị xóa trên server): chỉ tải ảnh của thẻ còn hiệu lực.
            if method == Method::Face
                && text(data, "status") == Some("active")
                && let Some(file_id) = text(data, "face_file_id")
            {
                changes.push(Change::Face(FaceRecord {
                    credential_id: CredentialId(stable_id(&item.entity_id)),
                    source: FaceSource::Bytes(download_face(file_id)?),
                    version,
                }));
            }
            Ok(changes)
        }
        _ => Ok(Vec::new()),
    }
}

impl HttpMasterData {
    /// Dùng trong thử nghiệm: đổi một mục JSON của server sang các `Change`, có tải ảnh mặt bằng `download_face`.
    #[cfg(test)]
    pub(crate) fn map_item(
        item: &str,
        download_face: &dyn Fn(&str) -> PortResult<Vec<u8>>,
    ) -> PortResult<Vec<Change>> {
        let parsed: ChangeItem = serde_json::from_str(item)
            .map_err(|error| PortError::new(ErrorKind::InvalidData, error.to_string()))?;
        map_change(&parsed, download_face)
    }
}
