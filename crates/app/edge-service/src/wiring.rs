//! Composition root: các "ổ cắm" mà `edge-service` cần được cắm vào, và `EdgeService` ghép mọi thứ lại.
//!
//! - [`Ports`]: các port lưu trữ và đồng hồ, dùng chung giữa các task (mỗi cái là `Arc<dyn ...>`).
//! - [`DeviceFactory`]: nơi **duy nhất** tạo thứ chạm thiết bị (bộ số, luồng sự kiện, loa, quản trị máy chấm công). Bản thật là
//!   [`crate::real_devices::RealDevices`]; test cắm bản giả từ `station-testkit`.
//! - [`EdgeService`]: một vòng điều phối gồm đồng bộ danh mục, so khớp cấu hình trạm, đẩy outbox và (chế độ inline) chạy các trụ.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use station_core::{PortResult, PumpId};
use station_ports::announcer::Announcer;
use station_ports::audit_log::AuditLog;
use station_ports::clock::Clock;
use station_ports::cloud_sink::CloudSink;
use station_ports::directory::Directory;
use station_ports::identity_source::IdentitySource;
use station_ports::master_data_source::{MasterDataSource, SensorRecord, TerminalRecord};
use station_ports::outbox_queue::OutboxQueue;
use station_ports::party_repo::PartyRepo;
use station_ports::pump_driver::PumpDriver;
use station_ports::sales_store::SalesStore;
use station_ports::terminal_admin::TerminalAdmin;
use topology_planner::PumpActivity;

use crate::outbox_relay::{OutboxRelay, RelaySettings};
use crate::pump_controller::ControllerSettings;
use crate::retire_task::PumpRetirer;
use crate::sync_task::{SwappableAdmin, SyncRunner, SyncSettings};
use crate::topology_task::{ExecutionMode, Supervisor};

/// Các port dùng chung giữa mọi task. Sao chép rẻ (chỉ tăng đếm tham chiếu).
#[derive(Clone)]
pub struct Ports {
    /// Đồng hồ của hệ thống (mọi mốc thời gian lấy từ đây).
    pub clock: Arc<dyn Clock>,
    /// Tra danh mục tài xế và xe.
    pub directory: Arc<dyn Directory>,
    /// Nhật ký xác thực (chỉ thêm).
    pub audit: Arc<dyn AuditLog>,
    /// Lưu phiên đổ và giao dịch.
    pub sales: Arc<dyn SalesStore>,
    /// Hàng đợi gửi đi.
    pub outbox: Arc<dyn OutboxQueue>,
    /// Ghi danh mục và cấu hình trạm cục bộ.
    pub repo: Arc<dyn PartyRepo>,
    /// Nguồn danh mục từ server.
    pub master: Arc<dyn MasterDataSource>,
    /// Nơi nhận dữ liệu đi.
    pub cloud: Arc<dyn CloudSink>,
}

/// Tạo các kết nối tới thiết bị theo cấu hình trạm. Bản thật mở cổng COM và nối máy chấm công; bản giả trả về thiết bị giả.
pub trait DeviceFactory: Send + Sync {
    /// Kênh điều khiển bộ số của một trụ.
    ///
    /// # Errors
    /// `Unavailable` nếu không mở được (ví dụ cổng COM không tồn tại). Trụ đó chưa chạy; lần so khớp sau sẽ thử lại.
    fn pump_driver(&self, sensor: &SensorRecord) -> PortResult<Box<dyn PumpDriver>>;

    /// Luồng sự kiện xác thực của máy chấm công một trụ.
    ///
    /// # Errors
    /// `Unavailable` nếu không tạo được luồng.
    fn identity_source(&self, terminal: &TerminalRecord) -> PortResult<Box<dyn IdentitySource>>;

    /// Bộ phát thông báo của một trụ (ra loa của máy chấm công của trụ đó).
    ///
    /// # Errors
    /// `Unavailable` nếu không tạo được.
    fn announcer(&self, pump: PumpId, terminal: &TerminalRecord) -> PortResult<Arc<dyn Announcer>>;

    /// Đường quản trị tới **tất cả** máy chấm công hiện có (dựng lại mỗi khi danh sách máy đổi).
    ///
    /// # Errors
    /// `Unavailable` nếu không tạo được.
    fn terminal_admin(&self, terminals: &[TerminalRecord]) -> PortResult<Arc<dyn TerminalAdmin>>;
}

/// Thiết lập chung của dịch vụ.
#[derive(Debug, Clone, Default)]
pub struct ServiceSettings {
    /// Thiết lập điều khiển mỗi trụ.
    pub controller: ControllerSettings,
    /// Thiết lập đồng bộ danh mục.
    pub sync: SyncSettings,
    /// Thiết lập đẩy outbox.
    pub relay: RelaySettings,
}

/// Dịch vụ chạy ở trạm.
pub struct EdgeService {
    supervisor: Supervisor,
    sync: SyncRunner,
    relay: OutboxRelay,
    retirer: PumpRetirer,
    admin: Arc<SwappableAdmin>,
    mode: ExecutionMode,
}

impl EdgeService {
    /// Ghép dịch vụ. Chưa làm I/O: mọi thứ bắt đầu ở lần [`EdgeService::step`] hoặc [`EdgeService::run`] đầu tiên.
    pub fn new(
        ports: Ports,
        devices: Arc<dyn DeviceFactory>,
        mode: ExecutionMode,
        settings: &ServiceSettings,
    ) -> Self {
        let admin = Arc::new(SwappableAdmin::default());
        Self {
            supervisor: Supervisor::new(
                ports.clone(),
                devices,
                mode,
                settings.controller.clone(),
                Arc::clone(&admin),
            ),
            sync: SyncRunner::new(ports.clone(), settings.sync.clone()),
            relay: OutboxRelay::new(&ports, settings.relay.clone()),
            retirer: PumpRetirer::new(ports),
            admin,
            mode,
        }
    }

    /// Một vòng điều phối:
    /// 1. đồng bộ danh mục (kéo từ server, đẩy xuống máy chấm công);
    /// 2. so khớp cấu hình trạm với các trụ đang chạy (bật, dừng, nối lại);
    /// 3. dọn trụ đã ngừng (xóa người trên máy chấm công, rồi xóa cấu hình trụ);
    /// 4. đẩy outbox lên cloud;
    /// 5. chế độ inline: cho từng trụ chạy một bước (chế độ thread: các trụ tự chạy).
    ///
    /// Lỗi của từng phần chỉ được ghi log, không làm hỏng các phần khác.
    pub fn step(&mut self) {
        self.sync.tick(&self.admin);
        self.supervisor.reconcile();
        let loaded = self.supervisor.take_loaded_terminals();
        if !loaded.is_empty() {
            self.sync.terminals_loaded(&loaded, &self.admin);
        }
        self.retirer
            .run(&self.admin, &self.supervisor.running_pumps());
        self.relay.run_once();
        if self.mode == ExecutionMode::Inline {
            self.supervisor.step_pumps();
        }
    }

    /// Chạy liên tục (mỗi `interval` một vòng) cho tới khi `stop` được bật, rồi khóa các trụ và dừng.
    pub fn run(&mut self, stop: &AtomicBool, interval: Duration) {
        while !stop.load(Ordering::Relaxed) {
            self.step();
            thread::sleep(interval);
        }
        self.shutdown();
    }

    /// Người vận hành yêu cầu đồng bộ ngay (cũng là cách gửi lại khi đồng bộ đã dừng sau quá nhiều lần lỗi).
    pub fn sync_now(&mut self) {
        self.retirer.retry_now();
        self.supervisor.retry_failed_pumps();
        self.sync.sync_now(&self.admin);
    }

    /// Dừng mọi trụ (khóa van trước) và thoát.
    pub fn shutdown(&mut self) {
        self.supervisor.shutdown();
    }

    /// Các trụ đang chạy, theo mã.
    #[must_use]
    pub fn running_pumps(&self) -> Vec<PumpId> {
        self.supervisor.running_pumps()
    }

    /// Hoạt động hiện tại của một trụ đang chạy.
    #[must_use]
    pub fn pump_activity(&self, pump: PumpId) -> Option<PumpActivity> {
        self.supervisor.activity(pump)
    }

    /// Trạng thái máy đồng bộ (để kiểm tra và hiển thị).
    #[must_use]
    pub const fn sync_state(&self) -> &sync_fsm::State {
        self.sync.state()
    }

    /// Chế độ inline: lấy bộ điều khiển của một trụ để kiểm tra trạng thái FSM (chế độ thread trả `None`).
    #[must_use]
    pub fn controller(&self, pump: PumpId) -> Option<&crate::pump_controller::PumpController> {
        self.supervisor.controller(pump)
    }
}
