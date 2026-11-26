//! Dọn trụ đã ngừng: xóa người trên máy chấm công của trụ, xong hết mới xóa cấu hình trụ ở trạm.
//!
//! Server là nơi quyết định: trụ bị ngừng thì được kéo về với `enabled = false`. `topology_task` khóa và dừng trụ trước (đang bơm thì chờ);
//! [`PumpRetirer`] chỉ đụng tới trụ **đã tắt và không còn chạy**:
//!
//! 1. Xóa trên máy chấm công từng người hệ thống có thể đã đẩy xuống (`DeletePerson` xóa luôn thẻ và mặt). Người được tạo trực tiếp trên máy
//!    không bị đụng tới.
//! 2. Xóa **hết** rồi mới xóa trụ, cảm biến, máy chấm công trong DB của trạm. Làm ngược thứ tự thì mất địa chỉ và mật khẩu máy, không dọn được nữa.
//!    Lịch sử phiên bơm, giao dịch và outbox giữ nguyên.
//!
//! Việc cần làm suy ra từ DB (trụ tắt còn trong DB) nên dịch vụ khởi động lại giữa chừng vẫn làm tiếp. Trụ được bật lại trước khi dọn xong thì
//! không còn trong diện dọn, và mọi người được đẩy lại đủ (dấu vân tay đã bị bỏ trước khi gửi lệnh xóa đầu tiên).
//!
//! Máy chấm công không liên lạc được thì giữ nguyên cấu hình và thử lại sau [`RETRY_AFTER`]. Máy được lắp sang trụ khác thì `PartyRepo::apply`
//! đã gỡ máy khỏi trụ cũ, nên trụ cũ được xóa mà không gửi lệnh nào.

use std::collections::{HashMap, HashSet};

use station_core::{DurationMs, ErrorKind, PortError, PortResult, PumpId, TimeMs};
use station_ports::party_repo::PumpSetup;
use station_ports::terminal_admin::{TerminalAdmin, TerminalCommand};

use crate::sync_task::{AUTH_COOLDOWN, SwappableAdmin};
use crate::wiring::Ports;

/// Dọn chưa xong thì chờ chừng này mới thử lại (bằng chu kỳ đồng bộ).
pub const RETRY_AFTER: DurationMs = DurationMs(60 * 1000);

/// Dọn các trụ đã ngừng.
pub struct PumpRetirer {
    ports: Ports,
    /// Trụ dọn chưa xong: chưa thử lại trước thời điểm này.
    waiting: HashMap<PumpId, TimeMs>,
}

impl PumpRetirer {
    /// Tạo bộ dọn.
    #[must_use]
    pub fn new(ports: Ports) -> Self {
        Self {
            ports,
            waiting: HashMap::new(),
        }
    }

    /// Bỏ mọi hạn chờ (người vận hành bấm đồng bộ ngay).
    pub fn retry_now(&mut self) {
        self.waiting.clear();
    }

    /// Một vòng: dọn mọi trụ đã tắt, không còn chạy và đã đến hạn. Lỗi chỉ ghi log.
    pub fn run(&mut self, admin: &SwappableAdmin, running: &[PumpId]) {
        let setups = match self.ports.repo.station_config() {
            Ok(setups) => setups,
            Err(error) => {
                log::error!("dọn trụ: không đọc được cấu hình trạm: {error}");
                return;
            }
        };
        let disabled: HashSet<PumpId> = setups
            .iter()
            .filter(|s| !s.pump.enabled)
            .map(|s| s.pump.id)
            .collect();
        // Trụ được bật lại hoặc đã dọn xong thì bỏ hạn chờ cũ.
        self.waiting.retain(|pump, _| disabled.contains(pump));

        let now = self.ports.clock.now();
        for setup in &setups {
            let id = setup.pump.id;
            // Còn chạy (đang bơm, chưa dừng được) thì chưa đụng tới.
            if setup.pump.enabled || running.contains(&id) {
                continue;
            }
            if self.waiting.get(&id).is_some_and(|until| now < *until) {
                continue;
            }
            match self.retire(setup, admin, now) {
                Ok(()) => {
                    self.waiting.remove(&id);
                }
                Err(error) => {
                    log::warn!(
                        "dọn trụ {}: chưa xong, giữ cấu hình và thử lại sau: {error}",
                        id.0
                    );
                    self.waiting.insert(id, now.saturating_add(RETRY_AFTER));
                }
            }
        }
    }

    /// Dọn máy chấm công (nếu trụ còn máy) rồi xóa cấu hình trụ.
    fn retire(&self, setup: &PumpSetup, admin: &SwappableAdmin, now: TimeMs) -> PortResult<()> {
        if let Some(terminal) = &setup.terminal {
            if !admin.is_ready() {
                return Err(PortError::unavailable(
                    "chưa có đường quản trị máy chấm công",
                ));
            }
            if admin
                .blocked_until(&terminal.id)
                .is_some_and(|until| now < until)
            {
                return Err(PortError::unavailable(
                    "máy chấm công đang bị hoãn vì từ chối tài khoản",
                ));
            }
            let parties = self.ports.repo.begin_terminal_cleanup(&terminal.id)?;
            let mut failed = None;
            for party in parties {
                let person = match self.ports.repo.person_state(party) {
                    Ok(person) => person,
                    Err(error) if error.kind() == ErrorKind::NotFound => continue,
                    Err(error) => return Err(error),
                };
                let command = TerminalCommand::DeletePerson {
                    employee_no: person.code,
                };
                if let Err(error) = admin.apply(&terminal.id, &command) {
                    match error.kind() {
                        // Lỗi của cả máy: dừng ngay, không gửi tiếp (sai mật khẩu nhiều lần làm máy khóa tài khoản).
                        ErrorKind::Unauthorized => {
                            admin.block(&terminal.id, now.saturating_add(AUTH_COOLDOWN));
                            return Err(error);
                        }
                        ErrorKind::Unavailable | ErrorKind::Timeout => return Err(error),
                        // Máy từ chối riêng người này: vẫn xóa những người còn lại, nhưng chưa coi là dọn xong.
                        _ => failed = Some(error),
                    }
                }
            }
            if let Some(error) = failed {
                return Err(error);
            }
        }
        if self.ports.repo.remove_disabled_pump(setup.pump.id)? {
            log::info!(
                "dọn trụ {} ({}): đã xóa người trên máy chấm công và cấu hình trụ ở trạm",
                setup.pump.id.0,
                setup.pump.name
            );
        }
        Ok(())
    }
}
