//! Sinh dữ liệu giả cho "server": cấu hình trạm (trụ, cảm biến, máy chấm công), tài xế, xe và credential của họ.
//!
//! Dùng khi server thật chưa có. Dữ liệu **xác định** (cùng cấu hình thì cùng kết quả, không dùng số ngẫu nhiên của hệ thống) và đủ đa dạng để
//! chạm các tình huống thật: người bị cấm, ngừng hoạt động, hết hạn, chưa tới hạn, thẻ đã thu hồi (kèm thẻ cấp lại), mặt, vân tay.
//!
//! # Quy ước của dữ liệu
//! - Mã người: xe `1..`, tài xế `1001..`. Mã credential: thẻ xe `10001..`, thẻ tài xế `20001..`, mặt `30001..`, vân tay `40001..`,
//!   thẻ cũ đã thu hồi `50001..`.
//! - `employeeNo` (`party.code`): xe `VEH0001`.., tài xế `DRV0001`..; credential mặt và vân tay dùng đúng mã đó.
//! - Thứ tự trong lô: cấu hình trạm, rồi người, rồi credential, rồi ảnh mặt. Người luôn đứng trước credential của họ.
//! - Mọi `version` là 1.

use station_core::{
    CredentialId, CredentialStatus, Method, PartyId, PartyKind, PartyStatus, Person, PumpId,
    Secret, SensorSerial, TerminalId, TimeMs,
};
use station_ports::master_data_source::{
    Change, CredentialRecord, FaceRecord, FaceSource, PartyRecord, PumpRecord, SensorRecord,
    TerminalRecord,
};

const DAY_MS: u64 = 86_400_000;

const FAMILY_NAMES: [&str; 12] = [
    "Nguyễn", "Trần", "Lê", "Phạm", "Hoàng", "Huỳnh", "Phan", "Vũ", "Võ", "Đặng", "Bùi", "Đỗ",
];
const MIDDLE_NAMES: [&str; 8] = ["Văn", "Minh", "Quốc", "Hữu", "Ngọc", "Thanh", "Đức", "Anh"];
const GIVEN_NAMES: [&str; 16] = [
    "An", "Bình", "Cường", "Dũng", "Hải", "Hùng", "Khoa", "Long", "Nam", "Phúc", "Quang", "Sơn",
    "Tâm", "Thắng", "Tuấn", "Việt",
];

/// Cấu hình của dữ liệu giả.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockConfig {
    /// Số tài xế.
    pub drivers: usize,
    /// Số xe.
    pub vehicles: usize,
    /// Số trụ (mỗi trụ một cảm biến và một máy chấm công).
    pub pumps: usize,
    /// Số thay đổi tối đa mỗi lô khi kéo.
    pub page_size: usize,
    /// Mốc "bây giờ" để dựng hiệu lực (hết hạn, chưa tới hạn).
    pub now: TimeMs,
    /// Hạt giống cho tên và biển số.
    pub seed: u64,
}

impl Default for MockConfig {
    /// 300 tài xế, 150 xe, 3 trụ, 200 thay đổi mỗi lô.
    fn default() -> Self {
        Self {
            drivers: 300,
            vehicles: 150,
            pumps: 3,
            page_size: 200,
            now: TimeMs(1_794_977_647_000),
            seed: 2026,
        }
    }
}

/// Mã người của xe thứ `index` (từ 0).
#[must_use]
pub fn vehicle_party_id(index: usize) -> PartyId {
    PartyId(i64::try_from(index).unwrap_or(0) + 1)
}

/// Mã người của tài xế thứ `index` (từ 0).
#[must_use]
pub fn driver_party_id(index: usize) -> PartyId {
    PartyId(i64::try_from(index).unwrap_or(0) + 1001)
}

/// Biến đổi `seed` và `n` thành một số giả ngẫu nhiên xác định (splitmix64).
fn mix(seed: u64, n: u64) -> u64 {
    let mut z = seed.wrapping_add(n.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn pick<'a>(items: &'a [&'a str], roll: u64) -> &'a str {
    let index = usize::try_from(roll % u64::try_from(items.len()).unwrap_or(1)).unwrap_or(0);
    items.get(index).copied().unwrap_or_default()
}

fn person_name(seed: u64, n: u64) -> String {
    format!(
        "{} {} {}",
        pick(&FAMILY_NAMES, mix(seed, n)),
        pick(&MIDDLE_NAMES, mix(seed, n + 1_000)),
        pick(&GIVEN_NAMES, mix(seed, n + 2_000)),
    )
}

fn plate(seed: u64, index: usize) -> String {
    let n = u64::try_from(index).unwrap_or(0);
    let province = 50 + mix(seed, n + 3_000) % 40;
    let series = ['A', 'B', 'C', 'D', 'E', 'F'];
    let letter = series
        .get(usize::try_from(mix(seed, n + 4_000) % 6).unwrap_or(0))
        .copied()
        .unwrap_or('A');
    format!("{province}{letter}-{:03}.{:02}", n / 100, n % 100)
}

/// Số thẻ 10 chữ số, duy nhất theo `n`.
fn card_number(n: u64) -> String {
    format!("{:010}", 1_000_000_000 + n * 7_919)
}

/// Trạng thái và hiệu lực theo chỉ số: phần lớn bình thường, vài ca đặc biệt.
fn status_and_validity(index: usize, now: TimeMs) -> (PartyStatus, Option<TimeMs>, Option<TimeMs>) {
    let status = if index % 25 == 7 {
        PartyStatus::Blocked
    } else if index % 40 == 11 {
        PartyStatus::Inactive
    } else {
        PartyStatus::Active
    };
    let (valid_from, valid_to) = if index % 30 == 5 {
        (None, Some(TimeMs(now.0.saturating_sub(30 * DAY_MS)))) // đã hết hạn
    } else if index % 45 == 9 {
        (Some(TimeMs(now.0 + 7 * DAY_MS)), None) // chưa tới hạn
    } else if index % 10 == 0 {
        (None, Some(TimeMs(now.0 + 365 * DAY_MS))) // còn một năm
    } else {
        (None, None)
    };
    (status, valid_from, valid_to)
}

fn credential(
    id: i64,
    party: PartyId,
    method: Method,
    external_id: String,
    status: CredentialStatus,
) -> Change {
    Change::Credential(CredentialRecord {
        id: CredentialId(id),
        party_id: party,
        method,
        external_id,
        status,
        cloud_id: format!("cred-{id}"),
        version: 1,
    })
}

/// Cấu hình trạm: trụ, cảm biến, máy chấm công (mỗi trụ một bộ).
fn topology(config: &MockConfig) -> Vec<Change> {
    let mut changes = Vec::new();
    for n in 1..=config.pumps {
        let pump = i64::try_from(n).unwrap_or(0);
        let serial = 1233 + u32::try_from(n).unwrap_or(0);
        changes.push(Change::Pump(PumpRecord {
            id: PumpId(pump),
            name: format!("Trụ {n}"),
            note: Some(format!("Trụ giả số {n}")),
            enabled: true,
            cloud_id: format!("pump-{pump}"),
            version: 1,
        }));
        changes.push(Change::Sensor(SensorRecord {
            serial: SensorSerial(serial),
            pump_id: PumpId(pump),
            com_port: format!("COM{n}"),
            baud: 9600,
            cloud_id: format!("sensor-{serial}"),
            version: 1,
        }));
        changes.push(Change::Terminal(TerminalRecord {
            id: TerminalId::new(format!("T{n}")),
            pump_id: PumpId(pump),
            host: format!("192.168.1.{}", 100 + n),
            port: 80,
            https: false,
            username: "admin".to_string(),
            password: Secret::new(format!("mock-password-{n}")),
            cloud_id: format!("terminal-{pump}"),
            version: 1,
        }));
    }
    changes
}

fn vehicle_changes(config: &MockConfig) -> (Vec<Change>, Vec<Change>) {
    let (mut parties, mut credentials) = (Vec::new(), Vec::new());
    for index in 0..config.vehicles {
        let id = vehicle_party_id(index);
        let n = u64::try_from(index).unwrap_or(0);
        let (status, valid_from, valid_to) = status_and_validity(index, config.now);
        parties.push(Change::Party(PartyRecord {
            person: Person {
                id,
                kind: PartyKind::Vehicle,
                code: format!("VEH{:04}", index + 1),
                name: format!("Xe {}", index + 1),
                status,
                valid_from,
                valid_to,
                allowed_here: true,
            },
            plate: Some(plate(config.seed, index)),
            cloud_id: format!("party-{}", id.0),
            version: 1,
        }));
        // Xe chỉ có thẻ NFC.
        credentials.push(credential(
            10_001 + i64::try_from(index).unwrap_or(0),
            id,
            Method::Card,
            card_number(n),
            CredentialStatus::Active,
        ));
    }
    (parties, credentials)
}

fn driver_changes(config: &MockConfig) -> (Vec<Change>, Vec<Change>, Vec<Change>) {
    let (mut parties, mut credentials, mut faces) = (Vec::new(), Vec::new(), Vec::new());
    for index in 0..config.drivers {
        let id = driver_party_id(index);
        let n = u64::try_from(index).unwrap_or(0);
        let offset = i64::try_from(index).unwrap_or(0);
        let code = format!("DRV{:04}", index + 1);
        let (status, valid_from, valid_to) = status_and_validity(index + 1_000, config.now);
        parties.push(Change::Party(PartyRecord {
            person: Person {
                id,
                kind: PartyKind::Driver,
                code: code.clone(),
                name: person_name(config.seed, n),
                status,
                valid_from,
                valid_to,
                allowed_here: true,
            },
            plate: None,
            cloud_id: format!("party-{}", id.0),
            version: 1,
        }));
        // Thẻ hiện tại; cứ 20 người có một thẻ cũ đã thu hồi (đã đổi thẻ).
        if index % 20 == 3 {
            credentials.push(credential(
                50_001 + offset,
                id,
                Method::Card,
                card_number(100_000 + n),
                CredentialStatus::Revoked,
            ));
        }
        credentials.push(credential(
            20_001 + offset,
            id,
            Method::Card,
            card_number(10_000 + n),
            CredentialStatus::Active,
        ));
        // Khoảng 80% có khuôn mặt (kèm ảnh), khoảng 1/3 có vân tay.
        if index % 5 != 0 {
            let face_id = 30_001 + offset;
            credentials.push(credential(
                face_id,
                id,
                Method::Face,
                code.clone(),
                CredentialStatus::Active,
            ));
            faces.push(Change::Face(FaceRecord {
                credential_id: CredentialId(face_id),
                source: FaceSource::Url(format!("http://mock.local/faces/{code}.jpg")),
                version: 1,
            }));
        }
        if index % 3 == 0 {
            credentials.push(credential(
                40_001 + offset,
                id,
                Method::Fingerprint,
                code,
                CredentialStatus::Active,
            ));
        }
    }
    (parties, credentials, faces)
}

/// Toàn bộ dữ liệu ban đầu, theo thứ tự: cấu hình trạm, người, credential, ảnh mặt.
#[must_use]
pub fn initial_changes(config: &MockConfig) -> Vec<Change> {
    let (vehicle_parties, vehicle_credentials) = vehicle_changes(config);
    let (driver_parties, driver_credentials, faces) = driver_changes(config);

    let mut changes = topology(config);
    changes.extend(vehicle_parties);
    changes.extend(driver_parties);
    changes.extend(vehicle_credentials);
    changes.extend(driver_credentials);
    changes.extend(faces);
    changes
}

/// Một đợt cập nhật mẫu từ "server" (để thử kéo tăng dần): cấm một tài xế, thu hồi thẻ một tài xế và cấp thẻ mới, thêm một tài xế mới.
///
/// Cần dữ liệu ban đầu có ít nhất 10 tài xế.
#[must_use]
pub fn update_wave(config: &MockConfig) -> Vec<Change> {
    let blocked = person_for_update(config, 2, PartyStatus::Blocked);
    let revoked_owner = driver_party_id(4);
    let new_index = config.drivers;
    let new_id = driver_party_id(new_index);
    let code = format!("DRV{:04}", new_index + 1);
    vec![
        // Cấm tài xế thứ 3: cùng mã, `version` 2.
        blocked,
        // Thu hồi thẻ của tài xế thứ 5 (version 2) rồi cấp thẻ mới.
        credential(
            20_001 + 4,
            revoked_owner,
            Method::Card,
            card_number(10_004),
            CredentialStatus::Revoked,
        )
        .with_version(2),
        credential(
            60_001,
            revoked_owner,
            Method::Card,
            card_number(200_000),
            CredentialStatus::Active,
        ),
        // Tài xế mới và thẻ của họ.
        Change::Party(PartyRecord {
            person: Person {
                id: new_id,
                kind: PartyKind::Driver,
                code,
                name: person_name(config.seed, u64::try_from(new_index).unwrap_or(0)),
                status: PartyStatus::Active,
                valid_from: None,
                valid_to: None,
                allowed_here: true,
            },
            plate: None,
            cloud_id: format!("party-{}", new_id.0),
            version: 1,
        }),
        credential(
            60_002,
            new_id,
            Method::Card,
            card_number(200_001),
            CredentialStatus::Active,
        ),
    ]
}

/// Bản `version` 2 của tài xế thứ `index`, đổi sang `status`.
fn person_for_update(config: &MockConfig, index: usize, status: PartyStatus) -> Change {
    let id = driver_party_id(index);
    let n = u64::try_from(index).unwrap_or(0);
    Change::Party(PartyRecord {
        person: Person {
            id,
            kind: PartyKind::Driver,
            code: format!("DRV{:04}", index + 1),
            name: person_name(config.seed, n),
            status,
            valid_from: None,
            valid_to: None,
            allowed_here: true,
        },
        plate: None,
        cloud_id: format!("party-{}", id.0),
        version: 2,
    })
}

trait WithVersion {
    fn with_version(self, version: u64) -> Self;
}

impl WithVersion for Change {
    fn with_version(self, version: u64) -> Self {
        match self {
            Self::Credential(mut record) => {
                record.version = version;
                Self::Credential(record)
            }
            Self::Party(mut record) => {
                record.version = version;
                Self::Party(record)
            }
            Self::Face(_)
            | Self::Pump(_)
            | Self::Sensor(_)
            | Self::Terminal(_)
            | Self::Removed(_)
            | Self::Gone { .. } => self,
        }
    }
}
