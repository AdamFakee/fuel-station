//! Giám sát các trụ: so khớp cấu hình trạm trong DB với các trụ đang chạy, rồi bật, dừng, nối lại.
//!
//! [`Supervisor::reconcile`] làm một vòng:
//! 1. đọc cấu hình trạm (`PartyRepo::station_config`), đổi sang kiểu của `topology-planner`;
//! 2. `validate`: sai thì **từ chối cả bản** (ghi log, giữ nguyên các trụ đang chạy);
//! 3. `plan` so với các trụ đang chạy (kèm hoạt động của từng trụ, để chỉ dừng hay đóng cổng khi đã khóa);
//! 4. thực thi từng việc: `StartPump`, `StopPump`, `RestartSensorLink`, `ReconnectTerminal`, `PushFullCatalog`;
//! 5. dựng lại đường quản trị máy chấm công nếu danh sách máy đổi.
//!
//! Cấu hình **chỉ do server sửa**; không có đường nào ở máy cục bộ sửa nó. Việc chưa an toàn (trụ đang bơm) không bị ép: `plan` không sinh lệnh, vòng sau thử lại.
//!
//! Hai chế độ chạy trụ ([`ExecutionMode`]): `Threaded` (mỗi trụ một thread, chạy thật) và `Inline` (test: bên ngoài gọi [`Supervisor::step_pumps`]).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use station_core::{PortResult, PumpId, TerminalId, TimeMs};
use station_ports::master_data_source::TerminalRecord;
use station_ports::party_repo::PumpSetup;
use topology_planner::{
    PumpActivity, RunningPump, SensorConfig, TerminalConfig, TopologyAction, plan, validate,
};

use crate::mapping::to_topology;
use crate::pump_controller::{ControllerSettings, PumpController, PumpIdentity};
use crate::pump_task::{ActivityCell, PumpWorker, spawn_thread};
use crate::sync_task::SwappableAdmin;
use crate::wiring::{DeviceFactory, Ports};
use station_core::DurationMs;

/// Trụ mở không được (ví dụ cổng COM chưa cắm) thì chờ chừng này mới thử lại; cấu hình trụ đổi thì thử ngay.
pub const PUMP_START_RETRY: DurationMs = DurationMs(1_000);

/// Cách chạy các trụ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionMode {
    /// Mỗi trụ một thread riêng (chạy thật).
    Threaded,
    /// Không thread: bên ngoài gọi từng bước (test, xác định).
    Inline,
}

/// Một trụ đang chạy.
struct Running {
    sensor: SensorConfig,
    terminal: TerminalConfig,
    runner: Runner,
}

enum Runner {
    Inline(Box<PumpWorker>),
    Threaded {
        stop: Arc<AtomicBool>,
        handle: JoinHandle<()>,
        activity: ActivityCell,
    },
}

impl Running {
    fn activity(&self) -> PumpActivity {
        match &self.runner {
            Runner::Inline(worker) => worker.controller().activity(),
            Runner::Threaded { activity, .. } => {
                activity.lock().map_or(PumpActivity::Pumping, |a| *a)
            }
        }
    }
}

/// Giám sát các trụ.
pub struct Supervisor {
    ports: Ports,
    devices: Arc<dyn DeviceFactory>,
    mode: ExecutionMode,
    settings: ControllerSettings,
    admin: Arc<SwappableAdmin>,
    running: HashMap<PumpId, Running>,
    admin_terminals: Vec<TerminalRecord>,
    /// Máy vừa được nạp kết nối, chờ vòng điều phối lấy đi để đẩy ngay.
    loaded_terminals: Vec<TerminalId>,
    /// Trụ mở lỗi: giờ được thử lại và cấu hình lúc lỗi.
    failed_starts: HashMap<PumpId, (TimeMs, PumpSetup)>,
}

impl Supervisor {
    /// Tạo bộ giám sát (chưa chạy trụ nào).
    #[must_use]
    pub fn new(
        ports: Ports,
        devices: Arc<dyn DeviceFactory>,
        mode: ExecutionMode,
        settings: ControllerSettings,
        admin: Arc<SwappableAdmin>,
    ) -> Self {
        Self {
            ports,
            devices,
            mode,
            settings,
            admin,
            running: HashMap::new(),
            admin_terminals: Vec::new(),
            loaded_terminals: Vec::new(),
            failed_starts: HashMap::new(),
        }
    }

    /// Các trụ đang chạy, theo mã.
    #[must_use]
    pub fn running_pumps(&self) -> Vec<PumpId> {
        let mut ids: Vec<PumpId> = self.running.keys().copied().collect();
        ids.sort();
        ids
    }

    /// Hoạt động của một trụ.
    #[must_use]
    pub fn activity(&self, pump: PumpId) -> Option<PumpActivity> {
        self.running.get(&pump).map(Running::activity)
    }

    /// Bộ điều khiển của một trụ (chỉ chế độ inline).
    #[must_use]
    pub fn controller(&self, pump: PumpId) -> Option<&PumpController> {
        match &self.running.get(&pump)?.runner {
            Runner::Inline(worker) => Some(worker.controller()),
            Runner::Threaded { .. } => None,
        }
    }

    /// Các máy chấm công vừa được nạp kết nối (đọc xong thì xóa).
    pub fn take_loaded_terminals(&mut self) -> Vec<TerminalId> {
        std::mem::take(&mut self.loaded_terminals)
    }

    /// Bỏ giờ hẹn của các trụ mở lỗi (người vận hành bấm đồng bộ ngay).
    pub fn retry_failed_pumps(&mut self) {
        self.failed_starts.clear();
    }

    /// Chế độ inline: cho mỗi trụ chạy một bước (không chờ sự kiện).
    pub fn step_pumps(&mut self) {
        let mut ids: Vec<PumpId> = self.running.keys().copied().collect();
        ids.sort();
        for id in ids {
            if let Some(Running {
                runner: Runner::Inline(worker),
                ..
            }) = self.running.get_mut(&id)
            {
                worker.step(DurationMs(0));
            }
        }
    }

    /// Một vòng so khớp. Lỗi chỉ ghi log (trụ đang chạy không bị ảnh hưởng).
    pub fn reconcile(&mut self) {
        let setups = match self.ports.repo.station_config() {
            Ok(setups) => setups,
            Err(error) => {
                log::error!("topology: không đọc được cấu hình trạm: {error}");
                return;
            }
        };
        let desired: Vec<_> = setups.iter().map(to_topology).collect();
        if let Err(errors) = validate(&desired) {
            for error in &errors {
                log::error!("topology: cấu hình từ server sai, giữ nguyên bản đang chạy: {error}");
            }
            return;
        }
        let running: Vec<RunningPump> = self
            .running
            .iter()
            .map(|(id, running)| RunningPump {
                id: *id,
                sensor: running.sensor.clone(),
                terminal: running.terminal.clone(),
                activity: running.activity(),
            })
            .collect();

        for action in plan(&desired, &running) {
            self.execute(&action, &setups);
        }
        self.refresh_admin(&setups);
    }

    fn execute(&mut self, action: &TopologyAction, setups: &[PumpSetup]) {
        match action {
            TopologyAction::StartPump(id) => self.start(*id, setups),
            TopologyAction::StopPump(id) => self.stop(*id),
            TopologyAction::RestartSensorLink(id) => {
                self.stop(*id);
                self.start(*id, setups);
            }
            TopologyAction::ReconnectTerminal(terminal) => {
                // Nối lại máy chấm công = dựng lại luồng sự kiện và loa của (các) trụ đang chạy dùng máy đó theo cấu hình mới.
                let owners: Vec<PumpId> = setups
                    .iter()
                    .filter(|s| s.terminal.as_ref().is_some_and(|t| t.id == *terminal))
                    .map(|s| s.pump.id)
                    .filter(|id| self.running.contains_key(id))
                    .collect();
                for id in owners {
                    self.stop(id);
                    self.start(id, setups);
                }
            }
            // Không đồng bộ ở đây: trụ mở lỗi làm việc này lặp lại ở mọi vòng. Máy mới được đẩy khi `refresh_admin` nạp kết nối của nó.
            TopologyAction::PushFullCatalog(_) => {}
        }
    }

    /// Dựng thiết bị và chạy một trụ. Lỗi dựng (ví dụ cổng COM không mở được) thì trụ chưa chạy; vòng sau thử lại.
    fn start(&mut self, id: PumpId, setups: &[PumpSetup]) {
        let Some(setup) = setups.iter().find(|s| s.pump.id == id) else {
            return;
        };
        let (Some(sensor), Some(terminal)) = (&setup.sensor, &setup.terminal) else {
            return;
        };
        let now = self.ports.clock.now();
        let waiting = self
            .failed_starts
            .get(&id)
            .is_some_and(|(retry_at, failed)| now < *retry_at && failed == setup);
        if waiting {
            return;
        }
        match self.build_worker(setup, sensor, terminal) {
            Ok(worker) => {
                self.failed_starts.remove(&id);
                let runner = match self.mode {
                    ExecutionMode::Inline => Runner::Inline(Box::new(worker)),
                    ExecutionMode::Threaded => {
                        let stop = Arc::new(AtomicBool::new(false));
                        let activity: ActivityCell = Arc::new(Mutex::new(PumpActivity::Pumping));
                        let handle = spawn_thread(worker, Arc::clone(&stop), Arc::clone(&activity));
                        Runner::Threaded {
                            stop,
                            handle,
                            activity,
                        }
                    }
                };
                let topology = to_topology(setup);
                if let (Some(sensor), Some(terminal)) = (topology.sensor, topology.terminal) {
                    log::info!("topology: đã chạy trụ {} ({})", id.0, setup.pump.name);
                    self.running.insert(
                        id,
                        Running {
                            sensor,
                            terminal,
                            runner,
                        },
                    );
                }
            }
            Err(error) => {
                log::error!("topology: chưa chạy được trụ {}: {error}", id.0);
                self.failed_starts
                    .insert(id, (now.saturating_add(PUMP_START_RETRY), setup.clone()));
            }
        }
    }

    fn build_worker(
        &self,
        setup: &PumpSetup,
        sensor: &station_ports::master_data_source::SensorRecord,
        terminal: &TerminalRecord,
    ) -> PortResult<PumpWorker> {
        let driver = self.devices.pump_driver(sensor)?;
        let source = self.devices.identity_source(terminal)?;
        let announcer = self.devices.announcer(setup.pump.id, terminal)?;
        let identity = PumpIdentity {
            pump: setup.pump.id,
            pump_name: setup.pump.name.clone(),
            sensor_serial: sensor.serial,
            terminal: terminal.id.clone(),
        };
        let mut controller = PumpController::new(
            identity,
            self.ports.clone(),
            driver,
            announcer,
            self.settings.clone(),
        );
        controller.startup(); // khóa bộ số trước khi nhận việc
        Ok(PumpWorker::new(controller, source))
    }

    /// Dừng một trụ: khóa van rồi thoát.
    fn stop(&mut self, id: PumpId) {
        let Some(running) = self.running.remove(&id) else {
            return;
        };
        match running.runner {
            Runner::Inline(mut worker) => worker.shutdown(),
            Runner::Threaded { stop, handle, .. } => {
                stop.store(true, Ordering::Relaxed);
                if handle.join().is_err() {
                    log::error!("topology: thread của trụ {} bị panic khi dừng", id.0);
                }
            }
        }
        log::info!("topology: đã dừng trụ {}", id.0);
    }

    /// Dựng lại đường quản trị khi danh sách máy chấm công đổi, rồi báo các máy vừa nạp (mới thêm, đổi cấu hình, hoặc dịch vụ vừa khởi
    /// động) để đẩy ngay: người của chúng đang chờ, vì lượt đẩy trước đó chạy khi chưa có kết nối. Các dòng `dead` của chúng được thử lại.
    fn refresh_admin(&mut self, setups: &[PumpSetup]) {
        let terminals: Vec<TerminalRecord> =
            setups.iter().filter_map(|s| s.terminal.clone()).collect();
        if terminals == self.admin_terminals {
            return;
        }
        match self.devices.terminal_admin(&terminals) {
            Ok(admin) => {
                let changed: Vec<TerminalId> = terminals
                    .iter()
                    .filter(|terminal| !self.admin_terminals.contains(terminal))
                    .map(|terminal| terminal.id.clone())
                    .collect();
                self.admin.set(admin, &changed);
                let now = self.ports.clock.now();
                for terminal in &changed {
                    match self.ports.repo.requeue_dead_sync_for(terminal, now) {
                        Ok(0) => {}
                        Ok(count) => log::info!(
                            "topology: nạp máy chấm công {}, thử lại {count} người đã lỗi trước đó",
                            terminal.as_str()
                        ),
                        Err(error) => {
                            log::error!("topology: không đưa được dòng lỗi về hàng chờ: {error}");
                        }
                    }
                }
                self.admin_terminals = terminals;
                self.loaded_terminals.extend(changed);
            }
            Err(error) => {
                log::error!("topology: không dựng được đường quản trị máy chấm công: {error}")
            }
        }
    }

    /// Dừng mọi trụ (khóa van trước).
    pub fn shutdown(&mut self) {
        let ids: Vec<PumpId> = self.running.keys().copied().collect();
        for id in ids {
            self.stop(id);
        }
    }
}
