//! Bộ điều khiển **một trụ bơm**: nối các FSM thuần với thế giới ngoài.
//!
//! Đây là nơi duy nhất cho một trụ mà các hàm thuần (`access-policy`, `pairing-fsm`, `pump-fsm`) được "chạy thật". Quy ước: FSM quyết định,
//! controller thực thi. Controller **không có luật nghiệp vụ**; nó chỉ
//!
//! 1. biến thứ nhận từ thiết bị thành `Event` (credential, phản hồi của bộ số, nhịp thời gian);
//! 2. đưa `Event` vào FSM;
//! 3. thực thi từng `Effect` FSM trả về (gửi lệnh, phát thông báo, ghi nhật ký, lưu giao dịch);
//! 4. đổi kết quả của bước 3 thành `Event` mới (phản hồi của bộ số, bị từ chối) cho tới khi FSM hết việc.
//!
//! # Luồng một lượt đổ
//! ```text
//! IdentityEvent --Directory--> Lookup --access-policy--> Verdict --AuditLog(credential)--> pairing-fsm
//!   Effect::Authorize --SalesStore.open_session--> AuditLog(pair_formed, unlock_requested) --> pump-fsm(Authorized)
//!   Effect::Send(cmd) --PumpDriver--> Reply --> pump-fsm ... Effect::Announce(Ready) --> session Ready, AuditLog(unlock_ok)
//!   (poll) Status Pumping --> session Pumping ... Status Finished --> Effect::Record(Completed) --> SalesStore.save_sale
//! ```
//!
//! # An toàn
//! - **Ghi trước khi hành động:** dòng `unlock_requested` được ghi TRƯỚC khi gửi lệnh mở khóa; ghi lỗi thì không mở.
//! - **Không chắc thì từ chối:** không ghi được nhật ký của một lượt chấp nhận thì coi như từ chối; trạng thái bộ số cũ hơn `status_max_age` thì không mở.
//! - **Luôn khóa lại:** khởi động và tắt đều phát lệnh khóa; sự cố khóa (`Faulted`) được thử lại định kỳ.
//! - **Không mất giao dịch:** lưu giao dịch lỗi thì giữ lại trong bộ nhớ và thử lại ở các nhịp sau.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use access_policy::{Lookup, Verdict, check};
use pairing_fsm::{Effect as PairEffect, Event as PairEvent, PairingFsm, State as PairState};
use pump_fsm::{
    DeviceReply, Effect as PumpEffect, Event as PumpEvent, PumpCommand, PumpFsm, PumpOutcome,
    State as PumpState,
};
use station_core::{
    DurationMs, IdentifiedParty, Ml, PartyId, PumpId, RejectReason, SensorSerial, SessionId,
    TerminalId, TimeMs,
};
use station_ports::announcer::{Announcer, Prompt};
use station_ports::audit_log::{
    AppendOutcome, AuditDecision, AuditEntry, AuditKind, AuditParty, TerminalStamp,
};
use station_ports::identity_source::IdentityEvent;
use station_ports::pump_driver::{DriverCommand, DriverReply, DriverState, PumpDriver};
use station_ports::sales_store::{NewSale, NewSession, SaveOutcome, SessionState};
use topology_planner::PumpActivity;

use crate::mapping::{device_status, from_driver_command, prompt_for, to_driver_command};
use crate::wiring::Ports;

/// Số lần hỏi trạng thái hụt liên tiếp thì coi là mất liên lạc khi đang bơm.
const POLL_FAILURES_BEFORE_ABORT: u32 = 3;

/// Thiết lập của một bộ điều khiển trụ.
#[derive(Debug, Clone)]
pub struct ControllerSettings {
    /// Lượng cài đặt gửi cho bộ số mỗi lần mở khóa (lượng xăng không giới hạn: đặt giá trị lớn nhất bộ số nhận). Mặc định 500 lít.
    pub limit: Ml,
    /// Khoảng cách giữa hai lần hỏi trạng thái bộ số. Mặc định 1 giây.
    pub poll_interval: DurationMs,
    /// Trạng thái bộ số cũ hơn mức này thì từ chối mở khóa. Mặc định 5 giây.
    pub status_max_age: DurationMs,
    /// Khoảng cách giữa hai lần thử khóa lại khi trụ `Faulted`. Mặc định 10 giây.
    pub retry_interval: DurationMs,
    /// Cửa sổ ghép cặp tài xế và xe. Mặc định 60 giây.
    pub pairing_window: DurationMs,
    /// Thời gian nhắc và hết giờ chờ bóp cò (cấu hình của `pump-fsm`).
    pub pump: pump_fsm::PumpConfig,
}

impl Default for ControllerSettings {
    fn default() -> Self {
        Self {
            limit: Ml(500_000),
            poll_interval: DurationMs(1_000),
            status_max_age: DurationMs(5_000),
            retry_interval: DurationMs(10_000),
            pairing_window: DurationMs::from_secs(pairing_fsm::DEFAULT_PAIRING_WINDOW_SECS),
            pump: pump_fsm::PumpConfig::default(),
        }
    }
}

/// Trụ này là trụ nào.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PumpIdentity {
    /// Mã trụ.
    pub pump: PumpId,
    /// Tên trụ lúc này (ghi vào phiên để thống kê).
    pub pump_name: String,
    /// Serial bộ số của trụ (ghi vào giao dịch).
    pub sensor_serial: SensorSerial,
    /// Máy chấm công của trụ (ghi vào nhật ký xác thực).
    pub terminal: TerminalId,
}

/// Phiên đổ đang diễn ra.
#[derive(Debug, Clone)]
struct ActiveSession {
    id: SessionId,
    driver: IdentifiedParty,
    vehicle: IdentifiedParty,
    state: SessionState,
    started_at: Option<TimeMs>,
}

/// Bộ điều khiển một trụ. Không tự chạy: ai gọi `on_identity`, `tick` thì nó mới làm việc (chế độ inline và thread dùng chung).
pub struct PumpController {
    identity: PumpIdentity,
    ports: Ports,
    driver: Box<dyn PumpDriver>,
    announcer: Arc<dyn Announcer>,
    settings: ControllerSettings,
    pairing: PairingFsm,
    pump: PumpFsm,
    session: Option<ActiveSession>,
    names: HashMap<PartyId, String>,
    last_poll: Option<TimeMs>,
    last_status_ok: Option<TimeMs>,
    /// Số thứ tự lần bơm quan sát được lúc trụ còn khóa (để nhận ra một lần bơm mới đã xong giữa hai lần hỏi).
    baseline_seq: Option<u32>,
    last_retry: Option<TimeMs>,
    poll_failures: u32,
    unsaved_sales: Vec<NewSale>,
}

impl PumpController {
    /// Tạo bộ điều khiển. Chưa gửi gì xuống bộ số: gọi [`PumpController::startup`].
    pub fn new(
        identity: PumpIdentity,
        ports: Ports,
        driver: Box<dyn PumpDriver>,
        announcer: Arc<dyn Announcer>,
        settings: ControllerSettings,
    ) -> Self {
        let pairing = PairingFsm::with_window(settings.pairing_window);
        let pump = PumpFsm::with_config(settings.pump.clone());
        Self {
            identity,
            ports,
            driver,
            announcer,
            settings,
            pairing,
            pump,
            session: None,
            names: HashMap::new(),
            last_poll: None,
            last_status_ok: None,
            baseline_seq: None,
            last_retry: None,
            poll_failures: 0,
            unsaved_sales: Vec::new(),
        }
    }

    /// Trụ nào.
    #[must_use]
    pub const fn identity(&self) -> &PumpIdentity {
        &self.identity
    }

    /// Trạng thái FSM của bộ số.
    #[must_use]
    pub const fn pump_state(&self) -> &PumpState {
        self.pump.state()
    }

    /// Trạng thái FSM ghép cặp.
    #[must_use]
    pub const fn pairing_state(&self) -> &PairState {
        self.pairing.state()
    }

    /// Số giao dịch chưa lưu được (đang chờ thử lại).
    #[must_use]
    pub fn unsaved_sales(&self) -> usize {
        self.unsaved_sales.len()
    }

    /// Hoạt động hiện tại, để `topology-planner` biết thay đổi nào áp được ngay.
    ///
    /// Trụ đã khóa không có phiên chờ là `Idle`; đã khóa nhưng đang chờ ghép cặp là `SessionPending`; mọi trạng thái còn lại (đang nối bộ số, đang mở khóa, chờ bóp cò,
    /// đang bơm, đang khóa, sự cố) là `Pumping`: chưa an toàn để dừng hay đóng cổng COM.
    #[must_use]
    pub fn activity(&self) -> PumpActivity {
        match self.pump.state() {
            PumpState::Locked => match self.pairing.state() {
                PairState::Idle => PumpActivity::Idle,
                PairState::HaveDriver { .. } | PairState::HaveVehicle { .. } => {
                    PumpActivity::SessionPending
                }
            },
            PumpState::Connecting
            | PumpState::Enabling(_)
            | PumpState::Ready { .. }
            | PumpState::Pumping { .. }
            | PumpState::Locking(_)
            | PumpState::Faulted { .. } => PumpActivity::Pumping,
        }
    }

    // ---- vào ---------------------------------------------------------------------------------------

    /// Khởi động: khóa bộ số trước khi nhận việc (bộ số có thể đang ở trạng thái lạ sau mất điện).
    pub fn startup(&mut self) {
        let effects = self.pump.startup();
        self.run_effects(effects);
    }

    /// Một lần xác thực từ máy chấm công.
    pub fn on_identity(&mut self, event: IdentityEvent) {
        let at = event.received_at;
        let lookup = match self.ports.directory.resolve(&event.credential) {
            Ok(Some(resolved)) => Lookup::Found(resolved),
            Ok(None) => Lookup::NotFound,
            Err(error) => {
                log::warn!(
                    "trụ {}: không tra được danh mục: {error}",
                    self.identity.pump.0
                );
                Lookup::Failed
            }
        };
        let party = match &lookup {
            Lookup::Found(resolved) => Some(AuditParty {
                id: resolved.person.id,
                kind: resolved.person.kind,
                name: resolved.person.name.clone(),
            }),
            Lookup::NotFound | Lookup::Failed => None,
        };
        let verdict = check(lookup, at);

        // Ghi nhật ký TRƯỚC khi hành động. Cùng một sự kiện đến hai đường thì đã xử lý rồi: bỏ.
        let mut entry = AuditEntry::new(at, AuditKind::Credential);
        entry.pump = Some(self.identity.pump);
        entry.terminal = Some(TerminalStamp {
            terminal: event.terminal.clone(),
            serial: event.terminal_serial,
            time: event.terminal_time.clone(),
        });
        entry.credential = Some(event.credential.clone());
        entry.party = party.clone();
        match &verdict {
            Verdict::Accept(_) => entry.decision = Some(AuditDecision::Accept),
            Verdict::Reject(reason) => {
                entry.decision = Some(AuditDecision::Reject);
                entry.reason = Some(*reason);
            }
        }
        let verdict = match self.ports.audit.append(&entry) {
            Ok(AppendOutcome::Appended) => verdict,
            Ok(AppendOutcome::Duplicate) => {
                log::debug!("trụ {}: sự kiện đã xử lý, bỏ qua", self.identity.pump.0);
                return;
            }
            Err(error) => {
                log::error!(
                    "trụ {}: không ghi được nhật ký xác thực: {error}",
                    self.identity.pump.0
                );
                // Không chắc thì không cho qua: lượt chấp nhận mà không ghi được bằng chứng thì từ chối.
                match verdict {
                    Verdict::Accept(_) => Verdict::Reject(RejectReason::DirectoryError),
                    rejected @ Verdict::Reject(_) => rejected,
                }
            }
        };

        let pairing_event = match verdict {
            Verdict::Accept(accepted) => {
                if let Some(person) = party {
                    self.names.insert(person.id, person.name);
                }
                PairEvent::Identified {
                    party: accepted,
                    at,
                }
            }
            Verdict::Reject(reason) => PairEvent::Rejected { reason, at },
        };
        let effects = self.pairing.handle(pairing_event);
        self.run_pairing_effects(effects, at);
    }

    /// Nhịp thời gian: hỏi trạng thái bộ số khi đến hạn, rồi cho các FSM kiểm tra hết hạn.
    pub fn tick(&mut self) {
        let now = self.ports.clock.now();
        self.retry_unsaved_sales();

        // Hỏi trạng thái trước, để một lần bóp cò vừa xảy ra không bị tính là "hết giờ chờ bóp cò".
        if self.due(self.last_poll, self.settings.poll_interval, now) {
            self.poll_status();
        }

        let effects = self.pairing.handle(PairEvent::Tick(now));
        self.run_pairing_effects(effects, now);
        let effects = self.pump.handle(PumpEvent::Tick(now));
        self.run_effects(effects);

        if matches!(self.pump.state(), PumpState::Faulted { .. })
            && self.due(self.last_retry, self.settings.retry_interval, now)
        {
            self.last_retry = Some(now);
            log::warn!("trụ {}: thử khóa lại sau sự cố", self.identity.pump.0);
            let effects = self.pump.handle(PumpEvent::Retry);
            self.run_effects(effects);
        }
    }

    /// Dừng: hủy phiên đang có, khóa bộ số.
    pub fn shutdown(&mut self) {
        let _ = self.pairing.handle(PairEvent::Reset);
        let effects = self.pump.handle(PumpEvent::Cancel);
        self.run_effects(effects);
    }

    // ---- ghép cặp và mở khóa ------------------------------------------------------------------------

    fn run_pairing_effects(&mut self, effects: Vec<PairEffect>, at: TimeMs) {
        for effect in effects {
            match effect {
                PairEffect::Authorize { driver, vehicle } => {
                    self.begin_session(driver, vehicle, at)
                }
                PairEffect::Announce(reason) => self.announce(Prompt::Rejected(reason)),
                PairEffect::SessionExpired { waiting } => {
                    let mut entry = AuditEntry::new(at, AuditKind::PairExpired);
                    entry.pump = Some(self.identity.pump);
                    entry.party = Some(self.snapshot(&waiting));
                    self.audit(&entry);
                }
            }
        }
    }

    /// Đủ tài xế và xe: mở phiên rồi mở khóa. Bất kỳ bước nào lỗi thì **không mở** và báo lỗi cho tài xế.
    fn begin_session(&mut self, driver: IdentifiedParty, vehicle: IdentifiedParty, at: TimeMs) {
        if !matches!(self.pump.state(), PumpState::Locked) {
            log::warn!(
                "trụ {}: ghép đủ cặp nhưng trụ đang bận, bỏ",
                self.identity.pump.0
            );
            self.announce(Prompt::Error);
            return;
        }
        if !self.status_is_fresh(at) {
            self.poll_status(); // thử lấy trạng thái mới ngay
            if !self.status_is_fresh(self.ports.clock.now()) {
                log::error!(
                    "trụ {}: chưa có trạng thái bộ số mới, từ chối mở khóa",
                    self.identity.pump.0
                );
                self.announce(Prompt::Error);
                return;
            }
        }

        let new_session = NewSession {
            driver: driver.party_id,
            vehicle: vehicle.party_id,
            driver_credential: driver.credential_id,
            vehicle_credential: vehicle.credential_id,
            pump: self.identity.pump,
            pump_name: self.identity.pump_name.clone(),
            paired_at: at,
        };
        let id = match self.ports.sales.open_session(&new_session) {
            Ok(id) => id,
            Err(error) => {
                log::error!("trụ {}: không mở được phiên: {error}", self.identity.pump.0);
                self.announce(Prompt::Error);
                return;
            }
        };

        let mut paired = AuditEntry::new(at, AuditKind::PairFormed);
        paired.pump = Some(self.identity.pump);
        paired.session = Some(id);
        paired.party = Some(self.snapshot(&driver));
        paired.detail = Some(format!("{{\"vehicle_id\":{}}}", vehicle.party_id.0));
        self.audit(&paired);

        // Write-ahead: ghi "sắp mở khóa" trước khi gửi lệnh. Không ghi được thì không mở.
        let mut requested = AuditEntry::new(at, AuditKind::UnlockRequested);
        requested.pump = Some(self.identity.pump);
        requested.session = Some(id);
        if let Err(error) = self.ports.audit.append(&requested) {
            log::error!(
                "trụ {}: không ghi được unlock_requested, hủy phiên: {error}",
                self.identity.pump.0
            );
            self.set_state(id, SessionState::Cancelled, at);
            self.announce(Prompt::Error);
            return;
        }

        self.set_state(id, SessionState::Unlocking, at);
        self.session = Some(ActiveSession {
            id,
            driver,
            vehicle,
            state: SessionState::Unlocking,
            started_at: None,
        });
        let effects = self.pump.handle(PumpEvent::Authorized {
            limit_ml: self.settings.limit,
            at,
        });
        self.run_effects(effects);
    }

    // ---- thực thi Effect của pump-fsm ---------------------------------------------------------------

    /// Thực thi lần lượt các Effect; Effect mới sinh ra (từ phản hồi của lệnh vừa gửi) được xếp vào cuối hàng.
    fn run_effects(&mut self, initial: Vec<PumpEffect>) {
        let mut queue: VecDeque<PumpEffect> = initial.into();
        while let Some(effect) = queue.pop_front() {
            match effect {
                PumpEffect::Send(command) => {
                    let event = self.send(command);
                    queue.extend(self.pump.handle(event));
                    self.after_transition();
                }
                PumpEffect::Announce(kind) => {
                    if kind == pump_fsm::PromptKind::Ready {
                        self.on_ready();
                    }
                    self.announce(prompt_for(kind));
                }
                PumpEffect::Record(outcome) => self.record_outcome(outcome),
                PumpEffect::Alert(message) => {
                    log::error!("trụ {}: CẢNH BÁO {message}", self.identity.pump.0);
                }
            }
        }
    }

    /// Gửi một lệnh xuống bộ số và đổi kết quả thành Event cho FSM.
    fn send(&mut self, command: PumpCommand) -> PumpEvent {
        match self.driver.send(to_driver_command(command)) {
            Ok(DriverReply::Ack(acked)) => {
                PumpEvent::Reply(DeviceReply::Ack(from_driver_command(acked)))
            }
            Ok(DriverReply::Status {
                state,
                dispensed,
                sale_seq,
            }) => PumpEvent::Reply(DeviceReply::Status {
                state: device_status(state),
                dispensed_ml: dispensed,
                seq: sale_seq,
            }),
            Err(error) => PumpEvent::CommandRejected {
                cmd: command,
                reason: error.message().to_string(),
            },
        }
    }

    /// Bộ số đã mở khóa xong: phiên sang `Ready` và ghi `unlock_ok`.
    fn on_ready(&mut self) {
        let now = self.ports.clock.now();
        let Some(session) = self.session.as_mut() else {
            return;
        };
        let id = session.id;
        session.state = SessionState::Ready;
        let mut ok = AuditEntry::new(now, AuditKind::UnlockOk);
        ok.pump = Some(self.identity.pump);
        ok.session = Some(id);
        self.audit(&ok);
        self.set_state(id, SessionState::Ready, now);
    }

    /// Sau mỗi bước FSM: nếu vừa chuyển sang `Pumping` thì phiên sang `Pumping`.
    fn after_transition(&mut self) {
        let now = self.ports.clock.now();
        if !matches!(self.pump.state(), PumpState::Pumping { .. }) {
            return;
        }
        let Some(session) = self.session.as_mut() else {
            return;
        };
        if session.state == SessionState::Ready {
            session.state = SessionState::Pumping;
            session.started_at = Some(now);
            let id = session.id;
            self.set_state(id, SessionState::Pumping, now);
        }
    }

    /// Kết quả cuối của một phiên do FSM báo.
    fn record_outcome(&mut self, outcome: PumpOutcome) {
        let now = self.ports.clock.now();
        let Some(session) = self.session.take() else {
            log::info!(
                "trụ {}: kết quả {outcome:?} không thuộc phiên nào (bỏ)",
                self.identity.pump.0
            );
            return;
        };
        match outcome {
            PumpOutcome::Completed { dispensed_ml, seq } => {
                let sale = NewSale {
                    session: session.id,
                    sensor_serial: self.identity.sensor_serial,
                    sale_seq: seq,
                    pumped: dispensed_ml,
                    cost_raw: None,
                    price_raw: None,
                    total_ml: None,
                    total_cash_raw: None,
                    raw_hex: None,
                    started_at: session.started_at,
                    finished_at: Some(now),
                    driver_name: self.name_of(session.driver.party_id),
                    vehicle_name: self.name_of(session.vehicle.party_id),
                    plate: None,
                };
                self.save_sale(sale);
            }
            PumpOutcome::TimedOut => self.set_state(session.id, SessionState::TimedOut, now),
            PumpOutcome::Cancelled => self.set_state(session.id, SessionState::Cancelled, now),
            PumpOutcome::Aborted { .. } => self.set_state(session.id, SessionState::Aborted, now),
            PumpOutcome::EnableFailed => {
                let mut failed = AuditEntry::new(now, AuditKind::UnlockFailed);
                failed.pump = Some(self.identity.pump);
                failed.session = Some(session.id);
                self.audit(&failed);
                self.set_state(session.id, SessionState::EnableFailed, now);
            }
        }
    }

    // ---- hỏi trạng thái -----------------------------------------------------------------------------

    /// Hỏi trạng thái bộ số và đưa vào FSM. Hỏi hụt nhiều lần liên tiếp khi đang bơm thì báo mất liên lạc.
    fn poll_status(&mut self) {
        let now = self.ports.clock.now();
        self.last_poll = Some(now);
        let events = match self.driver.send(DriverCommand::ReadStatus) {
            Ok(DriverReply::Status {
                state,
                dispensed,
                sale_seq,
            }) => {
                self.last_status_ok = Some(now);
                self.poll_failures = 0;
                self.status_events(state, dispensed, sale_seq)
            }
            Ok(DriverReply::Ack(_)) => return,
            Err(error) => {
                self.poll_failures += 1;
                log::warn!(
                    "trụ {}: hỏi trạng thái lỗi ({} lần): {error}",
                    self.identity.pump.0,
                    self.poll_failures
                );
                let pumping = matches!(self.pump.state(), PumpState::Pumping { .. });
                if pumping && self.poll_failures >= POLL_FAILURES_BEFORE_ABORT {
                    vec![PumpEvent::CommandRejected {
                        cmd: PumpCommand::ReadStatus,
                        reason: error.message().to_string(),
                    }]
                } else {
                    return;
                }
            }
        };
        for event in events {
            let effects = self.pump.handle(event);
            self.run_effects(effects);
            self.after_transition();
        }
    }

    /// Đổi một trạng thái đọc được thành Event cho FSM.
    ///
    /// **Bơm nhanh hơn nhịp hỏi:** nếu giữa hai lần hỏi tài xế bóp cò, bơm xong và nhả (đổ ít xăng, hoặc chạm hạn mức), lần hỏi chỉ thấy `Finished` mà chưa
    /// từng thấy `Pumping`, trong khi `pump-fsm` ở `Ready` bỏ qua `Finished` (vì bộ số giữ kết quả `Finished` của lần bơm TRƯỚC tới khi có lần mới). Giao dịch sẽ mất.
    /// Để phân biệt, controller nhớ số thứ tự lần bơm lúc trụ còn khóa: `Finished` với số thứ tự **khác** khi đang `Ready` là lần bơm mới, nên đưa thêm một quan sát
    /// `Pumping` trước để FSM đi đủ `Ready -> Pumping -> Completed`.
    fn status_events(
        &mut self,
        state: DriverState,
        dispensed: Ml,
        sale_seq: u32,
    ) -> Vec<PumpEvent> {
        let observed = PumpEvent::Reply(DeviceReply::Status {
            state: device_status(state),
            dispensed_ml: dispensed,
            seq: sale_seq,
        });
        let new_sale_finished_unseen = matches!(state, DriverState::Finished)
            && matches!(self.pump.state(), PumpState::Ready { .. })
            && self.baseline_seq != Some(sale_seq);
        if matches!(self.pump.state(), PumpState::Locked) {
            self.baseline_seq = Some(sale_seq);
        }
        if new_sale_finished_unseen {
            let pumping = PumpEvent::Reply(DeviceReply::Status {
                state: pump_fsm::DeviceStatus::Pumping,
                dispensed_ml: dispensed,
                seq: sale_seq,
            });
            return vec![pumping, observed];
        }
        vec![observed]
    }
    fn status_is_fresh(&self, at: TimeMs) -> bool {
        self.last_status_ok
            .is_some_and(|ok| at.saturating_since(ok) <= self.settings.status_max_age)
    }

    fn due(&self, last: Option<TimeMs>, interval: DurationMs, now: TimeMs) -> bool {
        last.is_none_or(|time| now.saturating_since(time) >= interval)
    }

    // ---- ghi ----------------------------------------------------------------------------------------

    fn save_sale(&mut self, sale: NewSale) {
        match self.ports.sales.save_sale(&sale) {
            Ok(SaveOutcome::Saved | SaveOutcome::Duplicate) => {}
            Err(error) => {
                log::error!(
                    "trụ {}: CHƯA lưu được giao dịch (giữ lại để thử lại): {error}",
                    self.identity.pump.0
                );
                self.unsaved_sales.push(sale);
            }
        }
    }

    fn retry_unsaved_sales(&mut self) {
        for sale in std::mem::take(&mut self.unsaved_sales) {
            match self.ports.sales.save_sale(&sale) {
                Ok(_) => log::info!("trụ {}: đã lưu giao dịch bị hoãn", self.identity.pump.0),
                Err(error) if error.is_retryable() => self.unsaved_sales.push(sale),
                Err(error) => {
                    log::error!(
                        "trụ {}: bỏ giao dịch không lưu được (lỗi không thử lại): {error}",
                        self.identity.pump.0
                    );
                }
            }
        }
    }

    fn set_state(&self, session: SessionId, state: SessionState, at: TimeMs) {
        if let Err(error) = self.ports.sales.set_session_state(session, state, at) {
            log::error!(
                "trụ {}: không đổi được trạng thái phiên {} sang {state:?}: {error}",
                self.identity.pump.0,
                session.0
            );
        }
    }

    fn audit(&self, entry: &AuditEntry) {
        if let Err(error) = self.ports.audit.append(entry) {
            log::error!(
                "trụ {}: không ghi được nhật ký {:?}: {error}",
                self.identity.pump.0,
                entry.kind
            );
        }
    }

    /// Phát thông báo. Lỗi chỉ ghi log: thông báo hỏng không được ảnh hưởng việc điều khiển bơm.
    fn announce(&self, prompt: Prompt) {
        if let Err(error) = self.announcer.announce(self.identity.pump, prompt) {
            log::warn!(
                "trụ {}: không phát được thông báo {prompt:?}: {error}",
                self.identity.pump.0
            );
        }
    }

    fn name_of(&self, party: PartyId) -> String {
        self.names
            .get(&party)
            .cloned()
            .unwrap_or_else(|| format!("#{}", party.0))
    }

    fn snapshot(&self, party: &IdentifiedParty) -> AuditParty {
        AuditParty {
            id: party.party_id,
            kind: party.kind,
            name: self.name_of(party.party_id),
        }
    }
}
