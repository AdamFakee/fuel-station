//! Đồng bộ danh mục: kéo từ server về DB cục bộ, rồi đẩy xuống các máy chấm công.
//!
//! [`SyncRunner`] bọc `sync-fsm` (điều phối và lùi lịch) và thực thi hai Effect của nó:
//!
//! - **`Pull`**: lặp `MasterDataSource::pull` từ con trỏ đã lưu, mỗi lô áp vào DB bằng `PartyRepo::apply` (một giao dịch, dời con trỏ cùng lúc) cho tới khi hết lô.
//! - **`Push`**: đọc các dòng đồng bộ còn việc (`PartyRepo::pending_sync`, mỗi dòng là MỘT NGƯỜI trên một máy). Với mỗi người: đọc trạng thái mong muốn
//!   từ DB cục bộ (`PartyRepo::person_state`), băm thành dấu vân tay (`sync-planner`) rồi so với dấu vân tay đã đẩy. Giống nhau thì đánh dấu xong, không gọi máy;
//!   khác thì dựng chuỗi lệnh của người đó (`person_steps`), gửi bằng `TerminalAdmin`, và chỉ khi xong hết mới ghi dấu vân tay mới (`mark_synced`).
//!
//! # Lỗi
//! - Máy chấm công không liên lạc được (`Unavailable`, `Timeout`): người đó giữ `pending`, các người còn lại của **máy đó** bỏ qua trong vòng này,
//!   máy khác vẫn được đẩy tiếp. Cả vòng báo `ApplyFailed` để `sync-fsm` lùi lịch. Lần đẩy dở giữa chừng đã bỏ dấu vân tay cũ nên lần sau đẩy lại từ đầu.
//! - Máy từ chối lệnh (`Rejected`): thử lại y nguyên vẫn bị từ chối nên dòng của người đó thành `dead` ngay (cảnh báo, giữ lại).
//! - Máy từ chối tài khoản (`Unauthorized`, HTTP 401 hoặc 403): đây là lỗi của CẢ MÁY. Dừng ngay với máy đó trong vòng này, KHÔNG
//!   đánh `dead` dòng nào (dòng vẫn `pending`), và không gọi lại máy đó trong [`AUTH_COOLDOWN`] hoặc cho tới khi cấu hình máy đổi
//!   (mật khẩu mới) hay người vận hành bấm đồng bộ ngay. Gửi tiếp từng lệnh với mật khẩu sai sẽ làm máy khoá tài khoản.
//! - Dòng lỗi quá `max_row_attempts` lần cũng thành `dead`.
//! - Máy của trụ đã tắt thì không đẩy gì; việc xóa người trên máy đó do `retire_task` làm.
//! - Người có khuôn mặt chưa có ảnh: chưa đẩy được, giữ `pending` (không gửi lệnh nào, không phải lỗi) và không chặn người khác.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};

use station_core::{
    DurationMs, ErrorKind, PartyId, PortError, PortResult, TerminalId, TerminalPerson, TimeMs,
};
use station_ports::party_repo::{SyncFailure, SyncRow};
use station_ports::terminal_admin::{TerminalAdmin, TerminalCommand};
use sync_fsm::{Effect, Event, SyncFsm, SyncPolicy};
use sync_planner::{
    DesiredPerson, PersonStep, PushedPerson, TerminalProgress, person_fingerprint, person_steps,
    plan,
};

use crate::wiring::Ports;

/// Thiết lập đồng bộ.
#[derive(Debug, Clone)]
pub struct SyncSettings {
    /// Chu kỳ, lùi lịch và số lần lỗi của cả chu kỳ (`sync-fsm`).
    pub policy: SyncPolicy,
    /// Một dòng đồng bộ lỗi quá số lần này thì `dead`.
    pub max_row_attempts: u32,
    /// Số dòng đồng bộ đọc tối đa mỗi vòng đẩy.
    pub batch: usize,
}

impl Default for SyncSettings {
    fn default() -> Self {
        Self {
            policy: SyncPolicy::default(),
            max_row_attempts: 8,
            batch: 10_000,
        }
    }
}

/// Sau khi máy từ chối tài khoản thì chờ chừng này mới thử lại (lâu hơn thời gian khoá thường gặp của máy chấm công không được,
/// nhưng đủ để một lần sai mật khẩu không biến thành nhiều lần sai mỗi chu kỳ 60 giây).
pub const AUTH_COOLDOWN: DurationMs = DurationMs(30 * 60 * 1000);

/// Đường quản trị có thể đổi bản bên trong: khi danh sách máy chấm công đổi, `topology_task` dựng lại và đặt vào đây,
/// còn `SyncRunner` luôn gọi qua cùng một đối tượng này.
#[derive(Default)]
pub struct SwappableAdmin {
    inner: Mutex<Option<Arc<dyn TerminalAdmin>>>,
    /// Máy đã từ chối tài khoản: không gọi lại cho tới thời điểm này.
    blocked: Mutex<HashMap<TerminalId, TimeMs>>,
}

impl SwappableAdmin {
    /// Đã có đường quản trị chưa (chưa có thì chưa đẩy được xuống máy nào).
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.inner.lock().is_ok_and(|slot| slot.is_some())
    }

    /// Đặt bản mới. Cấu hình máy đã đổi (có thể là mật khẩu mới) nên mọi hạn chờ cũ bị xóa.
    pub fn set(&self, admin: Arc<dyn TerminalAdmin>) {
        if let Ok(mut slot) = self.inner.lock() {
            *slot = Some(admin);
        }
        self.clear_blocks();
    }

    /// Không gọi máy `terminal` cho tới `until` (máy vừa từ chối tài khoản).
    pub fn block(&self, terminal: &TerminalId, until: TimeMs) {
        if let Ok(mut blocked) = self.blocked.lock() {
            blocked.insert(terminal.clone(), until);
        }
    }

    /// Máy `terminal` đang bị hoãn tới khi nào (`None` nếu không).
    #[must_use]
    pub fn blocked_until(&self, terminal: &TerminalId) -> Option<TimeMs> {
        self.blocked
            .lock()
            .ok()
            .and_then(|blocked| blocked.get(terminal).copied())
    }

    /// Bỏ mọi hạn chờ (người vận hành bấm đồng bộ ngay, hoặc cấu hình máy đổi).
    pub fn clear_blocks(&self) {
        if let Ok(mut blocked) = self.blocked.lock() {
            blocked.clear();
        }
    }
}

impl TerminalAdmin for SwappableAdmin {
    fn apply(&self, terminal: &TerminalId, command: &TerminalCommand) -> PortResult<()> {
        let admin = self.inner.lock().ok().and_then(|slot| slot.clone());
        match admin {
            Some(admin) => admin.apply(terminal, command),
            None => Err(PortError::unavailable(
                "chưa có đường quản trị máy chấm công",
            )),
        }
    }
}

/// Chạy chu kỳ đồng bộ.
pub struct SyncRunner {
    fsm: SyncFsm,
    ports: Ports,
    settings: SyncSettings,
}

impl SyncRunner {
    /// Tạo bộ chạy ở trạng thái `Idle` (lần `tick` đầu tiên bắt đầu ngay).
    #[must_use]
    pub fn new(ports: Ports, settings: SyncSettings) -> Self {
        Self {
            fsm: SyncFsm::new(settings.policy),
            ports,
            settings,
        }
    }

    /// Trạng thái của máy đồng bộ.
    #[must_use]
    pub const fn state(&self) -> &sync_fsm::State {
        self.fsm.state()
    }

    /// Nhịp thời gian: đến hạn thì chạy một chu kỳ.
    pub fn tick(&mut self, admin: &SwappableAdmin) {
        let now = self.ports.clock.now();
        self.drive(Event::Tick(now), admin);
    }

    /// Đồng bộ ngay (máy chấm công mới thêm, hoặc người vận hành yêu cầu).
    pub fn sync_now(&mut self, admin: &SwappableAdmin) {
        // Người vận hành chủ động: thử lại cả máy đang bị hoãn vì sai tài khoản (họ có thể vừa sửa mật khẩu hoặc mở khóa máy).
        admin.clear_blocks();
        self.drive(Event::SyncNow, admin);
    }

    /// Đưa một Event vào FSM rồi thực thi Effect cho tới khi hết việc (kết quả của Effect lại thành Event mới).
    fn drive(&mut self, first: Event, admin: &SwappableAdmin) {
        let mut events = std::collections::VecDeque::from([first]);
        while let Some(event) = events.pop_front() {
            for effect in self.fsm.handle(event) {
                match effect {
                    Effect::Pull => events.push_back(self.pull()),
                    Effect::Push => events.push_back(self.push(admin)),
                    Effect::RecordSynced => log::info!("đồng bộ: xong một chu kỳ"),
                    Effect::ScheduleRetry {
                        stage,
                        attempt,
                        retry_at,
                    } => {
                        log::warn!(
                            "đồng bộ: bước {stage:?} lỗi lần {attempt}, thử lại lúc {}",
                            retry_at.0
                        );
                    }
                    Effect::GiveUp { stage, attempts } => {
                        log::error!(
                            "đồng bộ: DỪNG sau {attempts} lần lỗi ở bước {stage:?}; cần can thiệp (SyncNow)"
                        );
                    }
                }
            }
        }
    }

    // ---- kéo ----------------------------------------------------------------------------------------

    fn pull(&self) -> Event {
        let at = self.ports.clock.now();
        match self.pull_all() {
            Ok(applied) => {
                if applied > 0 {
                    log::info!("đồng bộ: đã áp {applied} thay đổi từ server");
                }
                Event::Pulled
            }
            Err(error) => {
                log::warn!("đồng bộ: kéo từ server lỗi: {error}");
                Event::PullFailed { at }
            }
        }
    }

    /// Kéo và áp từng lô cho tới khi hết. Trả tổng số thay đổi đã áp.
    fn pull_all(&self) -> PortResult<usize> {
        let mut applied = 0;
        loop {
            let cursor = self.ports.repo.cursor()?;
            let batch = self.ports.master.pull(cursor.as_ref())?;
            let report = self.ports.repo.apply(&batch, self.ports.clock.now())?;
            applied += report.applied;
            if !batch.has_more {
                return Ok(applied);
            }
        }
    }

    // ---- đẩy ----------------------------------------------------------------------------------------

    fn push(&self, admin: &SwappableAdmin) -> Event {
        match self.push_all(admin) {
            Ok(()) => Event::Applied {
                at: self.ports.clock.now(),
            },
            Err(error) => {
                log::warn!("đồng bộ: đẩy xuống máy chấm công chưa xong: {error}");
                Event::ApplyFailed {
                    at: self.ports.clock.now(),
                }
            }
        }
    }

    fn push_all(&self, admin: &SwappableAdmin) -> PortResult<()> {
        let now = self.ports.clock.now();
        let rows = self.ports.repo.pending_sync(now, self.settings.batch)?;
        if rows.is_empty() {
            return Ok(());
        }
        // Đường quản trị chưa dựng (khởi động, cấu hình trạm vừa kéo về, chưa kịp áp): hoãn, KHÔNG ghi lỗi vào từng dòng.
        if !admin.is_ready() {
            return Err(PortError::unavailable(
                "chưa có đường quản trị máy chấm công",
            ));
        }

        let mut by_terminal: BTreeMap<TerminalId, Vec<SyncRow>> = BTreeMap::new();
        for row in rows {
            by_terminal
                .entry(row.key.terminal.clone())
                .or_default()
                .push(row);
        }

        // Máy của trụ đã tắt đang được dọn (`retire_task`): không đẩy người xuống nữa; các dòng vẫn `pending` để đẩy đủ nếu trụ bật lại.
        let retiring: HashSet<TerminalId> = self
            .ports
            .repo
            .station_config()?
            .into_iter()
            .filter(|setup| !setup.pump.enabled)
            .filter_map(|setup| setup.terminal.map(|terminal| terminal.id))
            .collect();

        let mut failures = 0;
        for (terminal, rows) in &by_terminal {
            if retiring.contains(terminal) {
                continue;
            }
            // Máy vừa từ chối tài khoản: chưa gọi lại (tránh làm khoá tài khoản). Không tính là lỗi của chu kỳ, để các việc
            // khác (kéo danh mục, máy khác) vẫn chạy; dòng của máy này vẫn `pending`.
            if admin
                .blocked_until(terminal)
                .is_some_and(|until| now < until)
            {
                continue;
            }
            failures += self.push_terminal(terminal, rows, admin, now);
        }
        if failures == 0 {
            Ok(())
        } else {
            Err(PortError::unavailable(format!(
                "{failures} lệnh xuống máy chấm công chưa thành công"
            )))
        }
    }

    /// Đẩy các dòng (mỗi dòng là một người) của một máy. Trả số người lỗi.
    ///
    /// So dấu vân tay mong muốn (băm từ DB cục bộ) với dấu vân tay đã đẩy: giống thì chỉ đánh dấu xong, không gọi máy; khác (hoặc chưa có)
    /// thì đẩy cả chuỗi lệnh của người đó.
    fn push_terminal(
        &self,
        terminal: &TerminalId,
        rows: &[SyncRow],
        admin: &SwappableAdmin,
        now: TimeMs,
    ) -> usize {
        let mut failures = 0;
        // Trạng thái mong muốn của từng người và dấu vân tay của nó.
        let mut states: HashMap<PartyId, (TerminalPerson, String)> = HashMap::new();
        let mut desired = Vec::with_capacity(rows.len());
        for row in rows {
            match self.ports.repo.person_state(row.key.party) {
                Ok(person) => {
                    let fingerprint = person_fingerprint(&person);
                    desired.push(DesiredPerson {
                        party: row.key.party,
                        fingerprint: fingerprint.clone(),
                    });
                    states.insert(row.key.party, (person, fingerprint));
                }
                Err(error) => {
                    log::error!("đồng bộ: không đọc được người {:?}: {error}", row.key);
                    failures += 1;
                }
            }
        }
        let progress = TerminalProgress {
            terminal: terminal.clone(),
            pushed: rows
                .iter()
                .filter_map(|row| {
                    row.pushed_fingerprint
                        .as_ref()
                        .map(|fingerprint| PushedPerson {
                            party: row.key.party,
                            fingerprint: fingerprint.clone(),
                        })
                })
                .collect(),
        };
        let to_push: HashSet<PartyId> = plan(&desired, &[progress])
            .into_iter()
            .map(|push| push.party)
            .collect();

        let mut offline = false;
        for row in rows {
            let Some((person, fingerprint)) = states.get(&row.key.party) else {
                continue;
            };
            if !to_push.contains(&row.key.party) {
                // Máy đã có đúng trạng thái này (ví dụ server chỉ tăng phiên bản): coi như xong, không gọi máy.
                if let Err(error) =
                    self.ports
                        .repo
                        .mark_synced(&row.key, fingerprint, row.generation, now)
                {
                    log::error!("đồng bộ: không đánh dấu được {:?}: {error}", row.key);
                }
                continue;
            }
            if offline {
                continue; // máy đang tắt: các người còn lại giữ nguyên `pending`, vòng sau thử lại
            }
            match self.push_person(terminal, row, person, fingerprint, admin, now) {
                Ok(()) => {}
                Err(error) if error.kind() == ErrorKind::Unauthorized => {
                    // Lỗi của cả máy: dừng ngay, hoãn máy này, không tính là lỗi chu kỳ.
                    admin.block(terminal, now.saturating_add(AUTH_COOLDOWN));
                    log::error!(
                        "đồng bộ: máy {} từ chối tài khoản ({error}); DỪNG đẩy xuống máy này {} phút, các dòng vẫn chờ. Kiểm tra mật khẩu máy trên admin, hoặc máy đang bị khóa tài khoản (đợi hoặc khởi động lại máy), rồi bấm đồng bộ ngay",
                        terminal.as_str(),
                        AUTH_COOLDOWN.0 / 60_000
                    );
                    offline = true;
                }
                Err(error) => {
                    failures += 1;
                    offline = matches!(error.kind(), ErrorKind::Unavailable | ErrorKind::Timeout);
                }
            }
        }
        failures
    }

    /// Đưa MỘT người về đúng trạng thái trên máy: dựng cả chuỗi lệnh (`person_steps`), gửi lần lượt, và chỉ khi xong hết mới ghi dấu vân tay.
    ///
    /// Chuỗi lệnh dựng xong HẾT trước khi gửi lệnh nào: nếu có bước chưa dựng được (khuôn mặt chưa có ảnh) thì người này chưa đẩy được,
    /// để `pending` (không gửi gì, không phải lỗi) và KHÔNG chặn người khác; ảnh về thì `apply` đặt lại dòng này. Chọn như vậy để không
    /// gửi dở rồi lặp lại "xóa hết thẻ, thêm thẻ" mỗi chu kỳ trong lúc chờ ảnh.
    fn push_person(
        &self,
        terminal: &TerminalId,
        row: &SyncRow,
        person: &TerminalPerson,
        fingerprint: &str,
        admin: &dyn TerminalAdmin,
        now: TimeMs,
    ) -> Result<(), PortError> {
        let mut commands = Vec::new();
        for step in person_steps(person) {
            match self.command_of(step) {
                Ok(Some(command)) => commands.push(command),
                Ok(None) => {
                    log::debug!(
                        "đồng bộ: người {:?} chưa đẩy được (khuôn mặt chưa có ảnh), để chờ",
                        row.key
                    );
                    return Ok(());
                }
                Err(error) => {
                    log::error!("đồng bộ: không dựng được lệnh cho {:?}: {error}", row.key);
                    return Err(error);
                }
            }
        }

        // Từ đây máy có thể ở trạng thái lưng chừng nếu lần đẩy bị dở: bỏ dấu vân tay cũ để lần sau chắc chắn đẩy lại.
        if let Err(error) = self.ports.repo.forget_pushed(&row.key) {
            log::error!(
                "đồng bộ: không bỏ được dấu vân tay cũ của {:?}: {error}",
                row.key
            );
        }
        for command in &commands {
            if let Err(error) = admin.apply(terminal, command) {
                return Err(self.record_failure(terminal, row, error, now));
            }
        }
        if let Err(error) = self
            .ports
            .repo
            .mark_synced(&row.key, fingerprint, row.generation, now)
        {
            log::error!(
                "đồng bộ: đã gửi nhưng không đánh dấu được {:?}: {error}",
                row.key
            );
        }
        Ok(())
    }

    /// Bước của planner thành lệnh gửi máy. `Ok(None)`: chưa dựng được (khuôn mặt chưa có ảnh).
    fn command_of(&self, step: PersonStep) -> PortResult<Option<TerminalCommand>> {
        Ok(Some(match step {
            PersonStep::UpsertPerson {
                employee_no,
                name,
                valid_from,
                valid_to,
            } => TerminalCommand::UpsertPerson {
                employee_no,
                name,
                valid_from,
                valid_to,
            },
            PersonStep::DeletePerson { employee_no } => {
                TerminalCommand::DeletePerson { employee_no }
            }
            PersonStep::DeleteAllCards { employee_no } => {
                TerminalCommand::DeleteAllCards { employee_no }
            }
            PersonStep::UpsertCard {
                employee_no,
                card_no,
            } => TerminalCommand::UpsertCard {
                employee_no,
                card_no,
            },
            PersonStep::UpsertFace {
                employee_no,
                credential,
            } => match self.ports.repo.face_source(credential)? {
                Some(image) => TerminalCommand::UpsertFace { employee_no, image },
                None => return Ok(None),
            },
            PersonStep::DeleteFace { employee_no } => TerminalCommand::DeleteFace { employee_no },
        }))
    }

    /// Ghi nhận một lệnh lỗi của người này và trả lại lỗi cho người gọi (quyết định dừng máy hay đi tiếp).
    fn record_failure(
        &self,
        terminal: &TerminalId,
        row: &SyncRow,
        error: PortError,
        now: TimeMs,
    ) -> PortError {
        match error.kind() {
            // Máy không tới được (tắt, mất mạng, quá thời gian chờ): lỗi của MÁY, không phải của người này.
            // Không ghi lỗi hay đếm lần thử cho dòng, dòng vẫn `pending` để thử lại khi máy sống lại; nhờ vậy nhật ký
            // kiểm toán không bao giờ báo một người hay xe "đẩy lỗi" chỉ vì máy đang tắt.
            ErrorKind::Unavailable | ErrorKind::Timeout => {
                log::warn!(
                    "đồng bộ: máy {} không kết nối được ({error}); giữ nguyên hàng chờ",
                    terminal.as_str()
                );
            }
            // Máy từ chối tài khoản: lỗi của cả máy, không phải của người. Giữ dòng `pending`, không ghi lỗi hay `dead`;
            // `push_terminal` dừng và hoãn máy này.
            ErrorKind::Unauthorized => {}
            _ => {
                let attempts = row.attempts.saturating_add(1);
                let failure =
                    if error.is_retryable() && attempts < self.settings.max_row_attempts {
                        SyncFailure::RetryAt(now.saturating_add(sync_fsm::backoff_delay(
                            &self.settings.policy,
                            attempts,
                        )))
                    } else {
                        SyncFailure::Dead
                    };
                if let Err(mark_error) =
                    self.ports
                        .repo
                        .mark_sync_failed(&row.key, error.message(), failure, now)
                {
                    log::error!(
                        "đồng bộ: không ghi được lỗi của {:?}: {mark_error}",
                        row.key
                    );
                }
                log::warn!(
                    "đồng bộ: máy {} lỗi ở người {}: {error}",
                    terminal.as_str(),
                    row.key.party.0
                );
            }
        }
        error
    }
}
