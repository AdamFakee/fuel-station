//! Đồng bộ danh mục: kéo từ server về DB cục bộ, rồi đẩy xuống các máy chấm công.
//!
//! [`SyncRunner`] làm hai việc có lịch RIÊNG, để một bên lỗi không làm bên kia dừng:
//!
//! - **Kéo** theo `sync-fsm`: mỗi 60 giây; lỗi thì thử lại thưa dần (tối đa 60 giây), không bao giờ bỏ.
//! - **Đẩy** tính riêng cho TỪNG MÁY chấm công: chạy sau mỗi lần kéo thành công, khi một máy đến giờ thử lại (kể cả lúc không có mạng tới
//!   server), và khi kết nối của một máy vừa được nạp. Máy mất kết nối thì riêng máy đó thử lại sau 5, 10, 20, 40 rồi mỗi 60 giây.
//!
//! Hai việc:
//!
//! - **`Pull`**: lặp `MasterDataSource::pull` từ con trỏ đã lưu, mỗi lô áp vào DB bằng `PartyRepo::apply` (một giao dịch, dời con trỏ cùng lúc) cho tới khi hết lô.
//! - **`Push`**: đọc các dòng đồng bộ còn việc (`PartyRepo::pending_sync`, mỗi dòng là MỘT NGƯỜI trên một máy). Với mỗi người: đọc trạng thái mong muốn
//!   từ DB cục bộ (`PartyRepo::person_state`), băm thành dấu vân tay (`sync-planner`) rồi so với dấu vân tay đã đẩy. Giống nhau thì đánh dấu xong, không gọi máy;
//!   khác thì dựng chuỗi lệnh của người đó (`person_steps`), gửi bằng `TerminalAdmin`, và chỉ khi xong hết mới ghi dấu vân tay mới (`mark_synced`).
//!
//! # Lỗi
//! - Máy chấm công không liên lạc được (`Unavailable`, `Timeout`): người đó giữ `pending`, các người còn lại của **máy đó** bỏ qua trong vòng này,
//!   máy khác vẫn được đẩy tiếp. Riêng máy đó được hẹn thử lại. Lần đẩy dở giữa chừng đã bỏ dấu vân tay cũ nên lần sau đẩy lại từ đầu.
//! - Máy từ chối lệnh (`Rejected`): thử lại y nguyên vẫn bị từ chối nên dòng của người đó thành `dead` ngay (cảnh báo, giữ lại).
//! - Máy từ chối tài khoản (`Unauthorized`, HTTP 401 hoặc 403): đây là lỗi của CẢ MÁY. Dừng ngay với máy đó trong vòng này, KHÔNG
//!   đánh `dead` dòng nào (dòng vẫn `pending`), và không gọi lại máy đó trong [`AUTH_COOLDOWN`] hoặc cho tới khi cấu hình CỦA MÁY ĐÓ đổi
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
    /// Chu kỳ kéo và thời gian lùi lịch (dùng cho cả việc kéo và việc thử lại từng máy chấm công).
    pub policy: SyncPolicy,
    /// Một dòng đồng bộ lỗi quá số lần này thì `dead`.
    pub max_row_attempts: u32,
    /// Số dòng đồng bộ đọc tối đa mỗi vòng đẩy.
    pub batch: usize,
    /// Mỗi vòng gửi lệnh cho tối đa chừng này người trên MỖI máy, rồi để các việc khác của vòng điều phối chạy; còn lại làm ở vòng ngay sau.
    /// Giới hạn tính theo người THỰC SỰ được gửi lệnh nên người chỉ cần đánh dấu xong hay đang chờ ảnh không chiếm chỗ.
    pub people_per_round: usize,
}

impl Default for SyncSettings {
    fn default() -> Self {
        Self {
            policy: SyncPolicy::default(),
            max_row_attempts: 8,
            batch: 10_000,
            people_per_round: 10,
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

    /// Đặt bản mới. `changed` là các máy mới thêm hoặc đổi cấu hình (có thể là mật khẩu mới): chỉ hạn chờ của chúng bị xóa, máy khác
    /// đang bị hoãn vì từ chối tài khoản vẫn giữ nguyên, nếu không một thay đổi không liên quan cũng đủ làm máy đó bị gọi lại và khóa.
    pub fn set(&self, admin: Arc<dyn TerminalAdmin>, changed: &[TerminalId]) {
        if let Ok(mut slot) = self.inner.lock() {
            *slot = Some(admin);
        }
        if let Ok(mut blocked) = self.blocked.lock() {
            for terminal in changed {
                blocked.remove(terminal);
            }
        }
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

/// Lịch thử lại của một máy chấm công đẩy chưa được.
#[derive(Debug, Clone, Copy)]
struct TerminalWait {
    /// Số lần liên tiếp không liên lạc được.
    attempt: u32,
    /// Chưa thử lại máy này trước mốc này.
    retry_at: TimeMs,
}

/// Kết quả đẩy xuống một máy trong một lượt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TerminalOutcome {
    /// Máy trả lời: người nào lỗi riêng đã được ghi vào dòng của người đó.
    Reached,
    /// Máy trả lời và đã đủ số người của lượt này, vẫn còn người chưa xét.
    MorePending,
    /// Không liên lạc được máy.
    Offline,
    /// Máy từ chối tài khoản.
    Unauthorized,
}

/// Chạy việc đồng bộ.
pub struct SyncRunner {
    fsm: SyncFsm,
    ports: Ports,
    settings: SyncSettings,
    /// Máy đẩy chưa được, đang chờ đến giờ thử lại.
    waits: HashMap<TerminalId, TerminalWait>,
    /// Còn việc đẩy chưa làm được vì đường quản trị chưa dựng xong.
    push_requested: bool,
}

impl SyncRunner {
    /// Tạo bộ chạy ở trạng thái `Idle` (lần `tick` đầu tiên bắt đầu ngay).
    #[must_use]
    pub fn new(ports: Ports, settings: SyncSettings) -> Self {
        Self {
            fsm: SyncFsm::new(settings.policy),
            ports,
            settings,
            waits: HashMap::new(),
            push_requested: false,
        }
    }

    /// Trạng thái lịch kéo.
    #[must_use]
    pub const fn state(&self) -> &sync_fsm::State {
        self.fsm.state()
    }

    /// Nhịp thời gian: đến hạn thì kéo; đẩy khi vừa kéo xong hoặc có máy đến giờ thử lại.
    pub fn tick(&mut self, admin: &SwappableAdmin) {
        let now = self.ports.clock.now();
        let pulled = self.drive(Event::Tick(now));
        let retry_due = self.waits.values().any(|wait| now >= wait.retry_at);
        if pulled || retry_due || self.push_requested {
            self.push(admin);
        }
    }

    /// Người vận hành yêu cầu đồng bộ ngay: bỏ mọi giờ hẹn và hạn chờ (họ có thể vừa sửa mật khẩu hoặc mở khóa máy), kéo rồi đẩy.
    pub fn sync_now(&mut self, admin: &SwappableAdmin) {
        admin.clear_blocks();
        self.waits.clear();
        self.drive(Event::SyncNow);
        self.push(admin);
    }

    /// Kết nối của các máy này vừa được nạp (máy mới hoặc cấu hình đổi): đẩy ngay, không đợi lịch. Không kéo thêm.
    pub fn terminals_loaded(&mut self, terminals: &[TerminalId], admin: &SwappableAdmin) {
        for terminal in terminals {
            self.waits.remove(terminal);
        }
        self.push(admin);
    }

    /// Đưa một Event vào FSM rồi thực thi Effect cho tới khi hết việc. Trả `true` nếu vừa kéo thành công.
    fn drive(&mut self, first: Event) -> bool {
        let mut pulled = false;
        let mut events = std::collections::VecDeque::from([first]);
        while let Some(event) = events.pop_front() {
            for effect in self.fsm.handle(event) {
                match effect {
                    Effect::Pull => events.push_back(self.pull()),
                    Effect::RecordSynced => pulled = true,
                    Effect::ScheduleRetry { attempt, retry_at } => {
                        log::warn!("đồng bộ: kéo lỗi lần {attempt}, thử lại lúc {}", retry_at.0);
                    }
                }
            }
        }
        pulled
    }

    // ---- kéo ----------------------------------------------------------------------------------------

    fn pull(&self) -> Event {
        let at = self.ports.clock.now();
        match self.pull_all() {
            Ok(applied) => {
                if applied > 0 {
                    log::info!("đồng bộ: đã áp {applied} thay đổi từ server");
                }
                Event::Pulled {
                    at: self.ports.clock.now(),
                }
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

    fn push(&mut self, admin: &SwappableAdmin) {
        self.push_requested = false;
        if let Err(error) = self.push_all(admin) {
            log::warn!("đồng bộ: đẩy xuống máy chấm công chưa xong: {error}");
        }
    }

    fn push_all(&mut self, admin: &SwappableAdmin) -> PortResult<()> {
        let now = self.ports.clock.now();
        let rows = self.ports.repo.pending_sync(now, self.settings.batch)?;

        // Máy của trụ đã tắt đang được dọn (`retire_task`): không đẩy người xuống nữa; các dòng vẫn `pending` để đẩy đủ nếu trụ bật lại.
        let retiring: HashSet<TerminalId> = self
            .ports
            .repo
            .station_config()?
            .into_iter()
            .filter(|setup| !setup.pump.enabled)
            .filter_map(|setup| setup.terminal.map(|terminal| terminal.id))
            .collect();

        let mut by_terminal: BTreeMap<TerminalId, Vec<SyncRow>> = BTreeMap::new();
        for row in rows {
            if !retiring.contains(&row.key.terminal) {
                by_terminal
                    .entry(row.key.terminal.clone())
                    .or_default()
                    .push(row);
            }
        }
        // Giờ hẹn đã qua mà máy không còn việc thì bỏ, nếu không nó gọi lại việc đẩy ở mọi vòng.
        self.waits
            .retain(|terminal, wait| now < wait.retry_at || by_terminal.contains_key(terminal));
        if by_terminal.is_empty() {
            return Ok(());
        }
        // Đường quản trị chưa dựng (khởi động, cấu hình trạm vừa kéo về, chưa kịp áp): hoãn, KHÔNG ghi lỗi vào từng dòng.
        if !admin.is_ready() {
            self.push_requested = true;
            return Ok(());
        }

        for (terminal, rows) in &by_terminal {
            // Máy vừa từ chối tài khoản: chưa gọi lại (tránh làm khóa tài khoản); hẹn đúng lúc hết hạn chờ.
            if let Some(until) = admin.blocked_until(terminal).filter(|until| now < *until) {
                self.waits.insert(
                    terminal.clone(),
                    TerminalWait {
                        attempt: 0,
                        retry_at: until,
                    },
                );
                continue;
            }
            let wait = self.waits.get(terminal).copied();
            if wait.is_some_and(|wait| now < wait.retry_at) {
                continue;
            }
            match self.push_terminal(terminal, rows, admin, now) {
                TerminalOutcome::Reached => {
                    self.waits.remove(terminal);
                }
                TerminalOutcome::MorePending => {
                    self.waits.remove(terminal);
                    self.push_requested = true;
                }
                TerminalOutcome::Offline => {
                    let attempt = wait.map_or(0, |wait| wait.attempt).saturating_add(1);
                    let retry_at =
                        now.saturating_add(sync_fsm::backoff_delay(&self.settings.policy, attempt));
                    self.waits
                        .insert(terminal.clone(), TerminalWait { attempt, retry_at });
                }
                TerminalOutcome::Unauthorized => {
                    self.waits.insert(
                        terminal.clone(),
                        TerminalWait {
                            attempt: 0,
                            retry_at: now.saturating_add(AUTH_COOLDOWN),
                        },
                    );
                }
            }
        }
        Ok(())
    }

    /// Đẩy các dòng (mỗi dòng là một người) của một máy.
    ///
    /// So dấu vân tay mong muốn (băm từ DB cục bộ) với dấu vân tay đã đẩy: giống thì chỉ đánh dấu xong, không gọi máy; khác (hoặc chưa có)
    /// thì đẩy cả chuỗi lệnh của người đó.
    fn push_terminal(
        &self,
        terminal: &TerminalId,
        rows: &[SyncRow],
        admin: &SwappableAdmin,
        now: TimeMs,
    ) -> TerminalOutcome {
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

        let started = std::time::Instant::now();
        let mut sent = 0;
        for (index, row) in rows.iter().enumerate() {
            if sent >= self.settings.people_per_round {
                log_round(terminal, sent, started, rows.len() - index);
                return TerminalOutcome::MorePending;
            }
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
            match self.push_person(terminal, row, person, fingerprint, admin, now) {
                Ok(true) => sent += 1,
                // Chưa gửi gì (đang chờ ảnh).
                Ok(false) => {}
                Err(error) if error.kind() == ErrorKind::Unauthorized => {
                    // Lỗi của cả máy: dừng ngay, hoãn máy này.
                    admin.block(terminal, now.saturating_add(AUTH_COOLDOWN));
                    log::error!(
                        "đồng bộ: máy {} từ chối tài khoản ({error}); DỪNG đẩy xuống máy này {} phút, các dòng vẫn chờ. Kiểm tra mật khẩu máy trên admin, hoặc máy đang bị khóa tài khoản (đợi hoặc khởi động lại máy), rồi bấm đồng bộ ngay",
                        terminal.as_str(),
                        AUTH_COOLDOWN.0 / 60_000
                    );
                    return TerminalOutcome::Unauthorized;
                }
                // Máy đang tắt: các người còn lại giữ nguyên `pending`, đến giờ hẹn thử lại.
                Err(error)
                    if matches!(error.kind(), ErrorKind::Unavailable | ErrorKind::Timeout) =>
                {
                    return TerminalOutcome::Offline;
                }
                // Lỗi riêng của người này (đã ghi vào dòng): đẩy tiếp người khác. Máy đã bị gọi nên vẫn tính vào lượt.
                Err(_) => sent += 1,
            }
        }
        if sent > 0 {
            log_round(terminal, sent, started, 0);
        }
        TerminalOutcome::Reached
    }

    /// Đưa MỘT người về đúng trạng thái trên máy: dựng cả chuỗi lệnh (`person_steps`), gửi lần lượt, và chỉ khi xong hết mới ghi dấu vân tay.
    ///
    /// Trả `true` nếu đã gửi lệnh xuống máy, `false` nếu người này chưa gửi được gì.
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
    ) -> Result<bool, PortError> {
        let mut commands = Vec::new();
        for step in person_steps(person) {
            match self.command_of(step) {
                Ok(Some(command)) => commands.push(command),
                Ok(None) => {
                    log::debug!(
                        "đồng bộ: người {:?} chưa đẩy được (khuôn mặt chưa có ảnh), để chờ",
                        row.key
                    );
                    return Ok(false);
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
        Ok(true)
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

/// Thời gian một lượt đẩy, để có số đo thật trên máy chấm công khi chỉnh cỡ lô.
fn log_round(terminal: &TerminalId, sent: usize, started: std::time::Instant, remaining: usize) {
    log::info!(
        "đồng bộ: máy {} đã gửi {sent} người trong {:.1} giây, còn {remaining} người trong hàng chờ",
        terminal.as_str(),
        started.elapsed().as_secs_f64()
    );
}
