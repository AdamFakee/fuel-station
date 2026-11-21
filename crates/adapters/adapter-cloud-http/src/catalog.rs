//! `Catalog`: danh mục và cấu hình trạm dưới dạng một tệp JSON, thay cho server khi dev.
//!
//! Tệp này chứa **mọi thứ server sẽ cấp**: cấu hình trạm (trụ, cảm biến, cổng COM, máy chấm công) và danh mục (tài xế, xe, thẻ, mặt, vân tay).
//! `FileMasterData` đọc nó và đưa cho `edge-service` qua đúng đường đồng bộ thật (`MasterDataSource`); công cụ `dev-console` sửa nó.
//! Dùng chung một bộ kiểu ở đây để hai bên không bao giờ lệch định dạng.
//!
//! # Quy ước
//! - Mỗi thực thể (trụ, cảm biến, máy chấm công, người, credential) có `version` từ 1; **sửa thì tăng `version`** (đồng bộ chỉ áp bản mới hơn).
//! - `revision` của cả tệp tăng mỗi lần lưu; nó là cursor của `FileMasterData`.
//! - Thời gian hiệu lực là **giây Unix** (UTC), `null` là không giới hạn.
//! - Ảnh mặt: `image` là đường dẫn tệp trên đĩa (đẩy xuống máy bằng `file:` URL).
//! - Người bị cấm hoặc ngừng hoạt động: đổi `status`, không xóa dòng (xóa không phải một `Change` của danh mục).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use station_core::{
    CredentialId, CredentialStatus, Method, PartyId, PartyKind, PartyStatus, Person, PumpId,
    Secret, SensorSerial, TerminalId, TimeMs,
};
use station_ports::master_data_source::{
    Change, CredentialRecord, FaceRecord, FaceSource, PartyRecord, PumpRecord, SensorRecord,
    TerminalRecord,
};

/// Phiên bản định dạng tệp.
pub const CATALOG_FORMAT: u32 = 1;

/// Loại đối tượng.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PersonKind {
    /// Tài xế.
    Driver,
    /// Xe.
    Vehicle,
}

/// Trạng thái người hoặc xe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PersonStatus {
    /// Đang hoạt động.
    Active,
    /// Bị cấm.
    Blocked,
    /// Ngừng hoạt động.
    Inactive,
}

/// Cách xác thực.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CredentialMethod {
    /// Thẻ từ hoặc NFC.
    Card,
    /// Khuôn mặt.
    Face,
    /// Vân tay (chưa đẩy xuống máy được).
    Fingerprint,
}

/// Trạng thái credential.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CredentialState {
    /// Còn dùng được.
    Active,
    /// Đã thu hồi.
    Revoked,
}

/// Cảm biến (bộ số) của một trụ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SensorEntry {
    /// Serial bộ số.
    pub serial: u32,
    /// Cổng COM, ví dụ `COM3`.
    pub com_port: String,
    /// Tốc độ baud.
    pub baud: u32,
    /// Phiên bản.
    pub version: u64,
}

/// Máy chấm công của một trụ.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalEntry {
    /// Mã máy, ví dụ `T1`.
    pub id: String,
    /// Địa chỉ IP.
    pub host: String,
    /// Cổng.
    pub port: u32,
    /// Dùng https hay không.
    pub https: bool,
    /// Tên đăng nhập.
    pub username: String,
    /// Mật khẩu (tệp dev, lưu nguyên văn).
    pub password: String,
    /// Phiên bản.
    pub version: u64,
}

impl std::fmt::Debug for TerminalEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TerminalEntry")
            .field("id", &self.id)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("https", &self.https)
            .field("username", &self.username)
            .field("password", &"***")
            .field("version", &self.version)
            .finish()
    }
}

/// Một trụ cùng cảm biến và máy chấm công của nó.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PumpEntry {
    /// Mã trụ.
    pub id: i64,
    /// Tên, ví dụ `Trụ 1`.
    pub name: String,
    /// Ghi chú.
    #[serde(default)]
    pub note: Option<String>,
    /// Bật hay tắt.
    pub enabled: bool,
    /// Phiên bản.
    pub version: u64,
    /// Cảm biến (thiếu thì cấu hình chưa đủ).
    #[serde(default)]
    pub sensor: Option<SensorEntry>,
    /// Máy chấm công (thiếu thì cấu hình chưa đủ).
    #[serde(default)]
    pub terminal: Option<TerminalEntry>,
}

/// Một credential của một người.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredentialEntry {
    /// Mã credential (duy nhất toàn catalog).
    pub id: i64,
    /// Cách xác thực.
    pub method: CredentialMethod,
    /// Mã số: số thẻ (thẻ) hoặc mã nhân viên (mặt, vân tay).
    pub external_id: String,
    /// Còn dùng hay đã thu hồi.
    pub status: CredentialState,
    /// Đường dẫn ảnh (chỉ khuôn mặt).
    #[serde(default)]
    pub image: Option<String>,
    /// Phiên bản.
    pub version: u64,
}

/// Một tài xế hoặc một xe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonEntry {
    /// Mã (duy nhất toàn catalog).
    pub id: i64,
    /// Tài xế hay xe.
    pub kind: PersonKind,
    /// Mã nhân viên hoặc mã xe (`employeeNo` trên máy chấm công): chữ và số, tối đa 32 ký tự.
    pub code: String,
    /// Tên tài xế hoặc mô tả xe.
    pub name: String,
    /// Biển số (chỉ xe).
    #[serde(default)]
    pub plate: Option<String>,
    /// Trạng thái.
    pub status: PersonStatus,
    /// Bắt đầu có hiệu lực, giây Unix (gồm mốc này).
    #[serde(default)]
    pub valid_from: Option<u64>,
    /// Hết hiệu lực từ giây Unix này (không gồm mốc).
    #[serde(default)]
    pub valid_to: Option<u64>,
    /// Được phép đổ ở cửa hàng này (chỉ có nghĩa với xe). Thiếu trường thì coi là được phép.
    #[serde(default = "allowed_by_default")]
    pub allowed_here: bool,
    /// Phiên bản.
    pub version: u64,
    /// Các credential.
    #[serde(default)]
    pub credentials: Vec<CredentialEntry>,
}

/// Giá trị mặc định của `allowed_here` khi cloud hoặc tệp danh mục không nêu.
const fn allowed_by_default() -> bool {
    true
}

/// Toàn bộ tệp danh mục.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Catalog {
    /// Phiên bản định dạng ([`CATALOG_FORMAT`]).
    pub format: u32,
    /// Tăng mỗi lần lưu; là cursor của nguồn danh mục.
    pub revision: u64,
    /// Các trụ.
    #[serde(default)]
    pub pumps: Vec<PumpEntry>,
    /// Tài xế và xe.
    #[serde(default)]
    pub people: Vec<PersonEntry>,
}

impl Default for Catalog {
    fn default() -> Self {
        Self {
            format: CATALOG_FORMAT,
            revision: 0,
            pumps: Vec::new(),
            people: Vec::new(),
        }
    }
}

/// Lỗi trong nội dung catalog.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CatalogError {
    /// Định dạng tệp không hỗ trợ.
    #[error("định dạng catalog {found} không được hỗ trợ (cần {CATALOG_FORMAT})")]
    UnsupportedFormat {
        /// Phiên bản đọc được.
        found: u32,
    },
    /// Nội dung không hợp lệ (kèm giải thích cho người sửa).
    #[error("{0}")]
    Invalid(String),
}

fn invalid(message: impl Into<String>) -> CatalogError {
    CatalogError::Invalid(message.into())
}

impl Catalog {
    /// Kiểm tra nội dung: mã duy nhất, `version` từ 1, luật nghiệp vụ của DB (xe chỉ có thẻ), mã nhân viên hợp lệ.
    ///
    /// # Errors
    /// [`CatalogError`] mô tả chỗ sai đầu tiên tìm thấy.
    pub fn validate(&self) -> Result<(), CatalogError> {
        if self.format != CATALOG_FORMAT {
            return Err(CatalogError::UnsupportedFormat { found: self.format });
        }
        let mut pump_ids = HashSet::new();
        let mut coms = HashSet::new();
        let mut terminals = HashSet::new();
        let mut addresses = HashSet::new();
        for pump in &self.pumps {
            if !pump_ids.insert(pump.id) {
                return Err(invalid(format!("trụ {} bị trùng mã", pump.id)));
            }
            if pump.version == 0 {
                return Err(invalid(format!("trụ {}: version phải từ 1", pump.id)));
            }
            if let Some(sensor) = &pump.sensor {
                if sensor.version == 0 {
                    return Err(invalid(format!(
                        "trụ {}: cảm biến cần version từ 1",
                        pump.id
                    )));
                }
                let com = sensor.com_port.trim().to_uppercase();
                if com.is_empty() {
                    return Err(invalid(format!("trụ {}: cổng COM rỗng", pump.id)));
                }
                if !coms.insert(com.clone()) {
                    return Err(invalid(format!("cổng {com} dùng cho hai trụ")));
                }
            }
            if let Some(terminal) = &pump.terminal {
                if terminal.version == 0 {
                    return Err(invalid(format!(
                        "trụ {}: máy chấm công cần version từ 1",
                        pump.id
                    )));
                }
                if terminal.id.trim().is_empty() {
                    return Err(invalid(format!("trụ {}: mã máy chấm công rỗng", pump.id)));
                }
                if !terminals.insert(terminal.id.clone()) {
                    return Err(invalid(format!(
                        "máy chấm công {} dùng cho hai trụ",
                        terminal.id
                    )));
                }
                if !(1..=65_535).contains(&terminal.port) {
                    return Err(invalid(format!(
                        "máy {}: cổng {} không hợp lệ",
                        terminal.id, terminal.port
                    )));
                }
                if !addresses.insert((terminal.host.trim().to_string(), terminal.port)) {
                    return Err(invalid(format!(
                        "hai máy chấm công cùng địa chỉ {}:{}",
                        terminal.host, terminal.port
                    )));
                }
            }
        }

        let mut person_ids = HashSet::new();
        let mut codes = HashSet::new();
        let mut credential_ids = HashSet::new();
        let mut active_numbers = HashSet::new();
        for person in &self.people {
            if !person_ids.insert(person.id) {
                return Err(invalid(format!("mã người {} bị trùng", person.id)));
            }
            if person.version == 0 {
                return Err(invalid(format!("{}: version phải từ 1", person.code)));
            }
            if person.code.is_empty()
                || person.code.len() > 32
                || !person.code.chars().all(|c| c.is_ascii_alphanumeric())
            {
                return Err(invalid(format!(
                    "mã {:?} không hợp lệ: chỉ chữ và số (không dấu, không khoảng trắng), tối đa 32 ký tự",
                    person.code
                )));
            }
            if !codes.insert(person.code.clone()) {
                return Err(invalid(format!("mã {} bị trùng", person.code)));
            }
            if person.plate.is_some() && person.kind == PersonKind::Driver {
                return Err(invalid(format!("{}: tài xế không có biển số", person.code)));
            }
            if let (Some(from), Some(to)) = (person.valid_from, person.valid_to) {
                if from >= to {
                    return Err(invalid(format!(
                        "{}: valid_from phải trước valid_to",
                        person.code
                    )));
                }
            }
            for credential in &person.credentials {
                if credential.version == 0 {
                    return Err(invalid(format!(
                        "{}: credential {} cần version từ 1",
                        person.code, credential.id
                    )));
                }
                if !credential_ids.insert(credential.id) {
                    return Err(invalid(format!("mã credential {} bị trùng", credential.id)));
                }
                if credential.external_id.trim().is_empty() {
                    return Err(invalid(format!(
                        "{}: credential {} thiếu mã số",
                        person.code, credential.id
                    )));
                }
                if person.kind == PersonKind::Vehicle && credential.method != CredentialMethod::Card
                {
                    return Err(invalid(format!(
                        "{}: xe chỉ có thẻ (không có mặt hay vân tay)",
                        person.code
                    )));
                }
                if credential.image.is_some() && credential.method != CredentialMethod::Face {
                    return Err(invalid(format!(
                        "{}: chỉ credential khuôn mặt mới có ảnh",
                        person.code
                    )));
                }
                if credential.status == CredentialState::Active
                    && !active_numbers.insert((credential.method, credential.external_id.clone()))
                {
                    return Err(invalid(format!(
                        "mã số {} đang được dùng bởi hai credential còn hiệu lực",
                        credential.external_id
                    )));
                }
            }
        }
        Ok(())
    }

    /// Đổi sang các `Change` mà `MasterDataSource` trả về, theo thứ tự: cấu hình trạm, người, credential, ảnh mặt (người luôn đứng trước credential của họ).
    ///
    /// # Errors
    /// [`CatalogError`] nếu [`Catalog::validate`] không qua.
    pub fn to_changes(&self) -> Result<Vec<Change>, CatalogError> {
        self.validate()?;
        let mut changes = Vec::new();
        for pump in &self.pumps {
            let id = PumpId(pump.id);
            changes.push(Change::Pump(PumpRecord {
                id,
                name: pump.name.clone(),
                note: pump.note.clone(),
                enabled: pump.enabled,
                cloud_id: format!("pump-{}", pump.id),
                version: pump.version,
            }));
            if let Some(sensor) = &pump.sensor {
                changes.push(Change::Sensor(SensorRecord {
                    serial: SensorSerial(sensor.serial),
                    pump_id: id,
                    com_port: sensor.com_port.trim().to_string(),
                    baud: sensor.baud,
                    cloud_id: format!("sensor-{}", sensor.serial),
                    version: sensor.version,
                }));
            }
            if let Some(terminal) = &pump.terminal {
                changes.push(Change::Terminal(TerminalRecord {
                    id: TerminalId::new(terminal.id.clone()),
                    pump_id: id,
                    host: terminal.host.trim().to_string(),
                    port: terminal.port,
                    https: terminal.https,
                    username: terminal.username.clone(),
                    password: Secret::new(terminal.password.clone()),
                    cloud_id: format!("terminal-{}", terminal.id),
                    version: terminal.version,
                }));
            }
        }
        for person in &self.people {
            changes.push(Change::Party(PartyRecord {
                person: Person {
                    id: PartyId(person.id),
                    kind: party_kind(person.kind),
                    code: person.code.clone(),
                    name: person.name.clone(),
                    status: party_status(person.status),
                    valid_from: person.valid_from.map(seconds_to_time),
                    valid_to: person.valid_to.map(seconds_to_time),
                    allowed_here: person.allowed_here,
                },
                plate: person.plate.clone(),
                cloud_id: format!("party-{}", person.id),
                version: person.version,
            }));
        }
        for person in &self.people {
            for credential in &person.credentials {
                changes.push(Change::Credential(CredentialRecord {
                    id: CredentialId(credential.id),
                    party_id: PartyId(person.id),
                    method: method(credential.method),
                    external_id: credential.external_id.clone(),
                    status: credential_status(credential.status),
                    cloud_id: format!("cred-{}", credential.id),
                    version: credential.version,
                }));
            }
        }
        for person in &self.people {
            for credential in &person.credentials {
                if let (CredentialMethod::Face, Some(image)) =
                    (credential.method, &credential.image)
                {
                    changes.push(Change::Face(FaceRecord {
                        credential_id: CredentialId(credential.id),
                        source: FaceSource::Url(format!("file:{image}")),
                        version: credential.version,
                    }));
                }
            }
        }
        Ok(changes)
    }
}

fn seconds_to_time(seconds: u64) -> TimeMs {
    TimeMs(seconds.saturating_mul(1000))
}

const fn party_kind(kind: PersonKind) -> PartyKind {
    match kind {
        PersonKind::Driver => PartyKind::Driver,
        PersonKind::Vehicle => PartyKind::Vehicle,
    }
}

const fn party_status(status: PersonStatus) -> PartyStatus {
    match status {
        PersonStatus::Active => PartyStatus::Active,
        PersonStatus::Blocked => PartyStatus::Blocked,
        PersonStatus::Inactive => PartyStatus::Inactive,
    }
}

const fn method(method: CredentialMethod) -> Method {
    match method {
        CredentialMethod::Card => Method::Card,
        CredentialMethod::Face => Method::Face,
        CredentialMethod::Fingerprint => Method::Fingerprint,
    }
}

const fn credential_status(state: CredentialState) -> CredentialStatus {
    match state {
        CredentialState::Active => CredentialStatus::Active,
        CredentialState::Revoked => CredentialStatus::Revoked,
    }
}
