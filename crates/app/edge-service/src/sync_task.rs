//! Đồng bộ danh mục: kéo từ server về DB cục bộ, rồi đẩy xuống các máy chấm công.
//!
//! [`SyncRunner`] bọc `sync-fsm` (điều phối và lùi lịch) và thực thi hai Effect của nó:
//!
//! - **`Pull`**: lặp `MasterDataSource::pull` từ con trỏ đã lưu, mỗi lô áp vào DB bằng `PartyRepo::apply` (một giao dịch, dời con trỏ cùng lúc) cho tới khi hết lô.
//! - **`Push`**: đọc các dòng đồng bộ còn việc (`PartyRepo::pending_sync`), mỗi máy chấm công lập kế hoạch bằng `sync-planner` (thêm người, thẻ, mặt; xóa ngược lại),
//!   dựng lệnh bằng `PartyRepo::command_for`, gửi bằng `TerminalAdmin`, rồi ghi `mark_synced` hoặc `mark_sync_failed` cho từng dòng.
//!
//! # Lỗi
//! - Máy chấm công không liên lạc được (`Unavailable`, `Timeout`): dòng đó được hẹn thử lại tăng dần, các lệnh còn lại của **máy đó** bỏ qua trong vòng này,
//!   máy khác vẫn được đẩy tiếp. Cả vòng báo `ApplyFailed` để `sync-fsm` lùi lịch.
//! - Máy từ chối lệnh (`Rejected`): thử lại y nguyên vẫn bị từ chối nên dòng đó thành `dead` ngay (cảnh báo, giữ lại).
//! - Dòng lỗi quá `max_row_attempts` lần cũng thành `dead`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};

use station_core::{ErrorKind, PortError, PortResult, TerminalId, TimeMs};
use station_ports::party_repo::{SyncAction, SyncFailure, SyncRecord, SyncRow};
use station_ports::terminal_admin::{TerminalAdmin, TerminalCommand};
use sync_fsm::{Effect, Event, SyncFsm, SyncPolicy};
use sync_planner::{Action, CatalogItem, PushedRecord, Record, TerminalProgress, plan};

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

/// Đường quản trị có thể đổi bản bên trong: khi danh sách máy chấm công đổi, `topology_task` dựng lại và đặt vào đây,
/// còn `SyncRunner` luôn gọi qua cùng một đối tượng này.
#[derive(Default)]
pub struct SwappableAdmin {
    inner: Mutex<Option<Arc<dyn TerminalAdmin>>>,
}

impl SwappableAdmin {
    /// Đã có đường quản trị chưa (chưa có thì chưa đẩy được xuống máy nào).
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.inner.lock().is_ok_and(|slot| slot.is_some())
    }

    /// Đặt bản mới.
    pub fn set(&self, admin: Arc<dyn TerminalAdmin>) {
        if let Ok(mut slot) = self.inner.lock() {
            *slot = Some(admin);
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

        let mut failures = 0;
        for (terminal, rows) in &by_terminal {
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

    /// Đẩy các dòng của một máy. Trả số lệnh lỗi.
    fn push_terminal(
        &self,
        terminal: &TerminalId,
        rows: &[SyncRow],
        admin: &dyn TerminalAdmin,
        now: TimeMs,
    ) -> usize {
        let catalog: Vec<CatalogItem> = rows
            .iter()
            .map(|row| CatalogItem {
                record: planner_record(row.key.record),
                action: planner_action(row.action),
                desired_version: row.desired_version,
            })
            .collect();
        let progress = TerminalProgress {
            terminal: terminal.clone(),
            pushed: rows
                .iter()
                .filter_map(|row| {
                    row.pushed_version.map(|version| PushedRecord {
                        record: planner_record(row.key.record),
                        version,
                    })
                })
                .collect(),
        };
        let ops = plan(&catalog, &[progress]);
        let row_of: HashMap<Record, &SyncRow> = rows
            .iter()
            .map(|row| (planner_record(row.key.record), row))
            .collect();

        let mut handled: HashSet<Record> = HashSet::new();
        let mut failures = 0;
        let mut offline = false;
        for op in ops {
            let Some(row) = row_of.get(&op.record).copied() else {
                continue;
            };
            handled.insert(op.record);
            if offline {
                continue; // máy đang tắt: các lệnh còn lại giữ nguyên `pending`, vòng sau thử lại
            }
            match self.send_row(terminal, row, op.version, admin, now) {
                Ok(()) => {}
                Err(error) => {
                    failures += 1;
                    offline = matches!(error.kind(), ErrorKind::Unavailable | ErrorKind::Timeout);
                }
            }
        }

        // Dòng mà kế hoạch không cần làm gì: xóa thứ máy chưa từng có thì coi như xong.
        for row in rows {
            let skipped = !handled.contains(&planner_record(row.key.record));
            if skipped && row.action == SyncAction::Delete && row.pushed_version.is_none() {
                if let Err(error) = self
                    .ports
                    .repo
                    .mark_synced(&row.key, row.desired_version, now)
                {
                    log::error!(
                        "đồng bộ: không đánh dấu được dòng bỏ qua {:?}: {error}",
                        row.key
                    );
                }
            }
        }
        failures
    }

    /// Dựng lệnh, gửi, rồi ghi kết quả của một dòng.
    fn send_row(
        &self,
        terminal: &TerminalId,
        row: &SyncRow,
        version: u64,
        admin: &dyn TerminalAdmin,
        now: TimeMs,
    ) -> Result<(), PortError> {
        let command = match self.ports.repo.command_for(row) {
            Ok(Some(command)) => command,
            // Chưa dựng được (vd khuôn mặt chưa có ảnh): để dòng lại, không phải lỗi.
            Ok(None) => return Ok(()),
            Err(error) => {
                log::error!("đồng bộ: không dựng được lệnh cho {:?}: {error}", row.key);
                return Err(error);
            }
        };
        match admin.apply(terminal, &command) {
            Ok(()) => {
                if let Err(error) = self.ports.repo.mark_synced(&row.key, version, now) {
                    log::error!(
                        "đồng bộ: đã gửi nhưng không đánh dấu được {:?}: {error}",
                        row.key
                    );
                }
                Ok(())
            }
            // Máy không tới được (tắt, mất mạng, quá thời gian chờ): lỗi của MÁY, không phải của bản ghi này.
            // Không ghi lỗi hay đếm lần thử cho dòng, dòng vẫn `pending` để thử lại khi máy sống lại; nhờ vậy nhật ký
            // kiểm toán không bao giờ báo một người hay xe "đẩy lỗi" chỉ vì máy đang tắt.
            Err(error) if matches!(error.kind(), ErrorKind::Unavailable | ErrorKind::Timeout) => {
                log::warn!(
                    "đồng bộ: máy {} không kết nối được ({error}); giữ nguyên hàng chờ",
                    terminal.as_str()
                );
                Err(error)
            }
            Err(error) => {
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
                    "đồng bộ: máy {} lỗi ở {:?}: {error}",
                    terminal.as_str(),
                    row.key.record
                );
                Err(error)
            }
        }
    }
}

const fn planner_record(record: SyncRecord) -> Record {
    match record {
        SyncRecord::Person(id) => Record::Person(id),
        SyncRecord::Card(id) => Record::Card(id),
        SyncRecord::Face(id) => Record::Face(id),
    }
}

const fn planner_action(action: SyncAction) -> Action {
    match action {
        SyncAction::Upsert => Action::Upsert,
        SyncAction::Delete => Action::Delete,
    }
}
