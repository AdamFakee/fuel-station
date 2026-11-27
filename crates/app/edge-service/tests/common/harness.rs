//! Bộ dựng chung cho các test luồng: ghép `EdgeService` thật với DB SQLite thật (file tạm), dữ liệu giả và thiết bị giả của `station-testkit`.
//!
//! Chạy chế độ **inline** (không thread) với đồng hồ tua tay, nên mỗi test xác định: gọi `step()` thì mọi thứ chạy đúng một vòng, và
//! thời gian chỉ trôi khi test gọi `advance`.
//!
//! File này được các test chung bằng `#[path = "common/harness.rs"] mod harness;` (mỗi file trong `tests/` là một crate riêng).
#![allow(
    dead_code,
    unreachable_pub,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "mỗi test luồng chỉ dùng một phần các hàm trợ giúp; module không được re-export nên `pub` chỉ để các test cùng crate dùng"
)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use adapter_cloud_http::{MockCloudSink, MockMasterData};
use adapter_sqlite::SqliteStore;
use edge_service::topology_task::ExecutionMode;
use edge_service::wiring::{DeviceFactory, EdgeService, Ports, ServiceSettings};
use rusqlite::{Connection, OpenFlags};
use station_core::{
    Credential, CredentialId, CredentialStatus, DurationMs, Method, PartyId, PartyKind,
    PartyStatus, Person, PortError, PortResult, PumpId, Secret, SensorSerial, TerminalId, TimeMs,
};
use station_ports::announcer::Announcer;
use station_ports::identity_source::IdentitySource;
use station_ports::master_data_source::{
    Change, CredentialRecord, Cursor, FaceRecord, FaceSource, MasterDataSource, PartyRecord,
    PullBatch, PumpRecord, SensorRecord, TerminalRecord,
};
use station_ports::pump_driver::PumpDriver;
use station_ports::terminal_admin::{TerminalAdmin, TerminalCommand};
use station_testkit::announcer::RecordingAnnouncer;
use station_testkit::clock::ManualClock;
use station_testkit::identity::{FakeIdentitySource, IdentityHandle};
use station_testkit::pump::{PumpHandle, SimPump};
use station_testkit::terminal::FakeTerminalAdmin;

/// Mốc bắt đầu của đồng hồ giả (18/11/2026 giờ +07).
pub const START_MS: u64 = 1_794_977_647_000;
const DAY_MS: u64 = 86_400_000;

// ---- danh tính mẫu ---------------------------------------------------------------------------------

/// Tài xế hợp lệ: mặt (mã `DRV0001`) và thẻ.
pub fn driver_face() -> Credential {
    Credential {
        method: Method::Face,
        external_id: "DRV0001".to_string(),
    }
}
/// Thẻ của tài xế hợp lệ.
pub fn driver_card() -> Credential {
    Credential {
        method: Method::Card,
        external_id: "DCARD0001".to_string(),
    }
}
/// Thẻ của xe hợp lệ.
pub fn vehicle_card() -> Credential {
    Credential {
        method: Method::Card,
        external_id: "VCARD0001".to_string(),
    }
}
/// Thẻ của tài xế bị cấm.
pub fn blocked_driver_card() -> Credential {
    Credential {
        method: Method::Card,
        external_id: "BLKCARD".to_string(),
    }
}
/// Thẻ của xe đã hết hạn.
pub fn expired_vehicle_card() -> Credential {
    Credential {
        method: Method::Card,
        external_id: "EXPCARD".to_string(),
    }
}
/// Thẻ không có trong danh mục.
pub fn unknown_card() -> Credential {
    Credential {
        method: Method::Card,
        external_id: "NOPE".to_string(),
    }
}

// ---- dữ liệu server mẫu ------------------------------------------------------------------------------

pub fn person(
    id: i64,
    kind: PartyKind,
    code: &str,
    name: &str,
    status: PartyStatus,
    valid_to: Option<TimeMs>,
) -> Person {
    Person {
        id: PartyId(id),
        kind,
        code: code.to_string(),
        name: name.to_string(),
        status,
        valid_from: None,
        valid_to,
    }
}

pub fn party(person: Person) -> Change {
    Change::Party(PartyRecord {
        cloud_id: format!("party-{}", person.id.0),
        person,
        plate: None,
        version: 1,
    })
}

pub fn credential(
    id: i64,
    party: i64,
    method: Method,
    code: &str,
    status: CredentialStatus,
    version: u64,
) -> Change {
    Change::Credential(CredentialRecord {
        id: CredentialId(id),
        party_id: PartyId(party),
        method,
        external_id: code.to_string(),
        status,
        cloud_id: format!("cred-{id}"),
        version,
    })
}

/// Cấu hình `pumps` trụ: trụ n có cảm biến serial `1233 + n` (COM n) và máy chấm công `Tn`.
pub fn topology(pumps: usize) -> Vec<Change> {
    let mut changes = Vec::new();
    for n in 1..=pumps {
        let id = i64::try_from(n).expect("n nhỏ");
        let serial = 1233 + u32::try_from(n).expect("n nhỏ");
        changes.push(pump_change(id, true, 1));
        changes.push(Change::Sensor(SensorRecord {
            serial: SensorSerial(serial),
            pump_id: PumpId(id),
            com_port: format!("COM{n}"),
            baud: 9600,
            cloud_id: format!("sensor-{serial}"),
            version: 1,
        }));
        changes.push(Change::Terminal(TerminalRecord {
            resync_seq: 0,
            id: TerminalId::new(format!("T{n}")),
            pump_id: PumpId(id),
            host: format!("192.168.1.{}", 100 + n),
            port: 80,
            https: false,
            username: "admin".to_string(),
            password: Secret::new("mat-khau"),
            cloud_id: format!("term-{id}"),
            version: 1,
        }));
    }
    changes
}

/// Bản ghi trụ (dùng cho cả lúc server tắt hoặc bật trụ).
pub fn pump_change(id: i64, enabled: bool, version: u64) -> Change {
    Change::Pump(PumpRecord {
        id: PumpId(id),
        name: format!("Trụ {id}"),
        note: None,
        enabled,
        cloud_id: format!("pump-{id}"),
        version,
    })
}

/// Người và credential mẫu:
/// - tài xế `DRV0001` "Tuấn" (id 1001): thẻ `DCARD0001`, mặt (kèm ảnh);
/// - xe `VEH0001` (id 1): thẻ `VCARD0001`;
/// - tài xế `BLK0001` bị cấm (id 1002): thẻ `BLKCARD`;
/// - xe `EXP0001` hết hạn từ hôm qua (id 2): thẻ `EXPCARD`.
pub fn people() -> Vec<Change> {
    let yesterday = TimeMs(START_MS - DAY_MS);
    vec![
        party(person(
            1,
            PartyKind::Vehicle,
            "VEH0001",
            "Xe 51A-123.45",
            PartyStatus::Active,
            None,
        )),
        party(person(
            2,
            PartyKind::Vehicle,
            "EXP0001",
            "Xe hết hạn",
            PartyStatus::Active,
            Some(yesterday),
        )),
        party(person(
            1001,
            PartyKind::Driver,
            "DRV0001",
            "Tuấn",
            PartyStatus::Active,
            None,
        )),
        party(person(
            1002,
            PartyKind::Driver,
            "BLK0001",
            "Bị cấm",
            PartyStatus::Blocked,
            None,
        )),
        credential(
            10_001,
            1,
            Method::Card,
            "VCARD0001",
            CredentialStatus::Active,
            1,
        ),
        credential(
            10_002,
            2,
            Method::Card,
            "EXPCARD",
            CredentialStatus::Active,
            1,
        ),
        credential(
            20_001,
            1001,
            Method::Card,
            "DCARD0001",
            CredentialStatus::Active,
            1,
        ),
        credential(
            20_002,
            1002,
            Method::Card,
            "BLKCARD",
            CredentialStatus::Active,
            1,
        ),
        credential(
            30_001,
            1001,
            Method::Face,
            "DRV0001",
            CredentialStatus::Active,
            1,
        ),
        Change::Face(FaceRecord {
            credential_id: CredentialId(30_001),
            source: FaceSource::Url("http://mock.local/faces/DRV0001.jpg".to_string()),
            version: 1,
        }),
    ]
}

// ---- nguồn danh mục có công tắc mạng -----------------------------------------------------------------

/// Nguồn danh mục giả có thể "mất mạng".
pub struct GatedMaster {
    inner: MockMasterData,
    online: AtomicBool,
    pulls: AtomicU64,
}

impl GatedMaster {
    /// Số lần trạm đã gọi kéo (mỗi trang một lần, kể cả lúc mất mạng).
    pub fn pulls(&self) -> u64 {
        self.pulls.load(Ordering::SeqCst)
    }

    pub fn set_online(&self, online: bool) {
        self.online.store(online, Ordering::SeqCst);
    }

    /// Server vừa có cập nhật.
    pub fn publish(&self, changes: Vec<Change>) {
        self.inner.publish(changes);
    }
}

impl MasterDataSource for GatedMaster {
    fn pull(&self, since: Option<&Cursor>) -> PortResult<PullBatch> {
        self.pulls.fetch_add(1, Ordering::SeqCst);
        if !self.online.load(Ordering::SeqCst) {
            return Err(PortError::unavailable("chưa có mạng tới server"));
        }
        self.inner.pull(since)
    }
}

// ---- thiết bị giả ---------------------------------------------------------------------------------------

/// Nhà máy thiết bị giả: mỗi cảm biến một `SimPump`, mỗi máy chấm công một hàng đợi sự kiện; loa và quản trị dùng chung.
pub struct FakeDevices {
    pumps: Mutex<HashMap<u32, PumpHandle>>,
    terminals: Mutex<HashMap<String, IdentityHandle>>,
    pub announcer: RecordingAnnouncer,
    pub admin: FakeTerminalAdmin,
    /// Serial cảm biến mà cổng COM \"không mở được\".
    broken: Mutex<std::collections::HashSet<u32>>,
    /// Số lần dịch vụ thử mở bộ số của từng cảm biến.
    driver_attempts: Mutex<HashMap<u32, usize>>,
}

impl FakeDevices {
    /// Giả lập cổng COM của cảm biến serial không mở được (hoặc mở lại được).
    pub fn set_pump_port_broken(&self, serial: u32, broken: bool) {
        let mut set = self.broken.lock().expect("khóa");
        if broken {
            set.insert(serial);
        } else {
            set.remove(&serial);
        }
    }

    pub fn driver_attempts(&self, serial: u32) -> usize {
        let attempts = self.driver_attempts.lock().expect("khóa");
        attempts.get(&serial).copied().unwrap_or(0)
    }

    pub fn new() -> Self {
        Self {
            driver_attempts: Mutex::new(HashMap::new()),
            broken: Mutex::new(std::collections::HashSet::new()),
            pumps: Mutex::new(HashMap::new()),
            terminals: Mutex::new(HashMap::new()),
            announcer: RecordingAnnouncer::new(),
            admin: FakeTerminalAdmin::new(),
        }
    }

    /// Bộ số giả của cảm biến `serial` (tạo nếu chưa có).
    pub fn pump(&self, serial: u32) -> PumpHandle {
        let mut pumps = self.pumps.lock().expect("khóa");
        pumps
            .entry(serial)
            .or_insert_with(|| SimPump::new(0).1)
            .clone()
    }

    /// Đầu nạp sự kiện của máy chấm công `id`.
    pub fn terminal(&self, id: &str) -> IdentityHandle {
        let mut terminals = self.terminals.lock().expect("khóa");
        terminals
            .entry(id.to_string())
            .or_insert_with(|| FakeIdentitySource::new(TerminalId::new(id)).1)
            .clone()
    }
}

impl DeviceFactory for FakeDevices {
    fn pump_driver(&self, sensor: &SensorRecord) -> PortResult<Box<dyn PumpDriver>> {
        *self
            .driver_attempts
            .lock()
            .expect("khóa")
            .entry(sensor.serial.0)
            .or_insert(0) += 1;
        if self.broken.lock().expect("khóa").contains(&sensor.serial.0) {
            return Err(PortError::unavailable(format!(
                "không mở được cổng {}",
                sensor.com_port
            )));
        }
        Ok(Box::new(self.pump(sensor.serial.0).new_driver()))
    }

    fn identity_source(&self, terminal: &TerminalRecord) -> PortResult<Box<dyn IdentitySource>> {
        Ok(Box::new(self.terminal(terminal.id.as_str()).source()))
    }

    fn announcer(
        &self,
        _pump: PumpId,
        _terminal: &TerminalRecord,
    ) -> PortResult<Arc<dyn Announcer>> {
        Ok(Arc::new(self.announcer.clone()))
    }

    fn terminal_admin(&self, terminals: &[TerminalRecord]) -> PortResult<Arc<dyn TerminalAdmin>> {
        Ok(Arc::new(LoadedTerminals {
            known: terminals.iter().map(|t| t.id.clone()).collect(),
            inner: self.admin.clone(),
        }))
    }
}

/// Như đường quản trị thật: chỉ gửi được tới các máy đã nạp lúc dựng; máy khác chưa có kết nối.
struct LoadedTerminals {
    known: std::collections::HashSet<TerminalId>,
    inner: FakeTerminalAdmin,
}

impl TerminalAdmin for LoadedTerminals {
    fn apply(&self, terminal: &TerminalId, command: &TerminalCommand) -> PortResult<()> {
        if !self.known.contains(terminal) {
            return Err(PortError::unavailable(format!(
                "chưa có kết nối tới máy chấm công {}",
                terminal.as_str()
            )));
        }
        self.inner.apply(terminal, command)
    }
}

// ---- harness ----------------------------------------------------------------------------------------------

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Toàn bộ môi trường của một test.
pub struct Harness {
    pub clock: ManualClock,
    pub store: Arc<SqliteStore>,
    pub master: Arc<GatedMaster>,
    pub cloud: Arc<MockCloudSink>,
    pub devices: Arc<FakeDevices>,
    pub service: EdgeService,
    next_serial: u64,
    /// PHẢI là trường cuối: các trường trước (kết nối SQLite) được hủy trước, rồi mới xóa tệp (Windows không xóa được tệp đang mở).
    db: TempDb,
}

/// Tệp DB tạm, tự xóa khi hủy.
struct TempDb {
    path: PathBuf,
}

impl Drop for TempDb {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm"] {
            let mut path = self.path.clone().into_os_string();
            path.push(suffix);
            let _ = std::fs::remove_file(PathBuf::from(path));
        }
    }
}

impl Harness {
    /// `pumps` trụ và bộ người mẫu. Chưa chạy gì: gọi `step()`.
    pub fn new(pumps: usize) -> Self {
        let mut changes = topology(pumps);
        changes.extend(people());
        Self::with_changes(changes)
    }

    /// Dữ liệu server tùy ý.
    pub fn with_changes(changes: Vec<Change>) -> Self {
        Self::with_mode(changes, ExecutionMode::Inline)
    }

    /// Dữ liệu server tùy ý và chế độ chạy trụ (Threaded để thử thread thật).
    pub fn with_mode(changes: Vec<Change>, mode: ExecutionMode) -> Self {
        // Tên duy nhất: mã tiến trình (Windows tái sử dụng rất nhanh) cộng nano giây cộng bộ đếm trong tiến trình.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let db_path = std::env::temp_dir().join(format!(
            "edge-flow-{}-{nanos}-{}.db",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let store = Arc::new(SqliteStore::open(&db_path).expect("mở DB tạm"));
        let clock = ManualClock::new(START_MS);
        let master = Arc::new(GatedMaster {
            inner: MockMasterData::from_changes(changes, 200),
            online: AtomicBool::new(true),
            pulls: AtomicU64::new(0),
        });
        let cloud = Arc::new(MockCloudSink::new());
        let devices = Arc::new(FakeDevices::new());

        let ports = Ports {
            clock: Arc::new(clock.clone()),
            directory: store.clone(),
            audit: store.clone(),
            sales: store.clone(),
            outbox: store.clone(),
            repo: store.clone(),
            master: master.clone(),
            cloud: cloud.clone(),
        };
        let service = EdgeService::new(ports, devices.clone(), mode, &ServiceSettings::default());
        Self {
            clock,
            store,
            master,
            cloud,
            devices,
            service,
            next_serial: 0,
            db: TempDb { path: db_path },
        }
    }

    /// Một vòng điều phối.
    pub fn step(&mut self) {
        self.service.step();
    }

    /// Tua đồng hồ.
    pub fn advance_ms(&self, ms: u64) {
        self.clock.advance(DurationMs(ms));
    }

    pub fn advance_secs(&self, secs: u64) {
        self.advance_ms(secs * 1000);
    }

    pub fn now(&self) -> TimeMs {
        use station_ports::clock::Clock;
        self.clock.now()
    }

    /// Bộ số giả của trụ `n` (serial `1233 + n`).
    pub fn sim(&self, pump: u32) -> PumpHandle {
        self.devices.pump(1233 + pump)
    }

    /// Quẹt `credential` ở máy chấm công của trụ `pump`.
    pub fn present(&mut self, pump: u32, credential: Credential) {
        self.next_serial += 1;
        let serial = self.next_serial;
        self.devices
            .terminal(&format!("T{pump}"))
            .present(credential, self.now(), serial);
    }

    /// Chạy một lần bơm hoàn chỉnh ở trụ 1 (mặt tài xế + thẻ xe, bơm 25 825 ml, nhả cò). Kết thúc khi trụ đã khóa lại và giao dịch đã vào outbox.
    pub fn complete_one_sale(&mut self) {
        self.step();
        self.present(1, driver_face());
        self.present(1, vehicle_card());
        self.step();
        assert!(self.sim(1).pull_trigger(), "van phải đã mở");
        self.sim(1).dispense(25_825);
        self.advance_secs(1);
        self.step();
        self.sim(1).release_trigger();
        self.advance_secs(1);
        self.step();
    }

    // ---- đọc DB bằng kết nối riêng (chỉ đọc) ----

    fn read_connection(&self) -> Connection {
        Connection::open_with_flags(&self.db.path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .expect("mở DB chỉ đọc")
    }

    /// Giá trị số nguyên đầu tiên của câu truy vấn.
    pub fn count(&self, sql: &str) -> i64 {
        self.read_connection()
            .query_row(sql, [], |row| row.get(0))
            .expect("truy vấn")
    }

    /// Cột đầu tiên của mọi dòng, dạng chuỗi.
    pub fn strings(&self, sql: &str) -> Vec<String> {
        let connection = self.read_connection();
        let mut statement = connection.prepare(sql).expect("chuẩn bị");
        statement
            .query_map([], |row| row.get::<_, String>(0))
            .expect("truy vấn")
            .map(|r| r.expect("dòng"))
            .collect()
    }

    /// Các dòng nhật ký xác thực dạng `kind:decision:reason`, theo thứ tự ghi.
    pub fn audit(&self) -> Vec<String> {
        self.strings("SELECT kind || ':' || coalesce(decision, '') || ':' || coalesce(reason, '') FROM auth_log ORDER BY id")
    }

    /// Trạng thái của phiên mới nhất.
    pub fn last_session_state(&self) -> String {
        self.strings("SELECT state FROM fuel_session ORDER BY id DESC LIMIT 1")
            .into_iter()
            .next()
            .unwrap_or_default()
    }
}

/// Chờ tới khi `condition` đúng (tối đa 5 giây thật). Dùng cho chế độ thread, nơi các trụ chạy nền.
pub fn wait_until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while std::time::Instant::now() < deadline {
        if condition() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("hết 5 giây mà chưa thấy: {what}");
}
