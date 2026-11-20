//! `FakeTerminalAdmin`: máy chấm công giả cho đường quản trị. Ghi lại các lệnh nhận được; có thể giả lập máy tắt.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use station_core::{PortError, PortResult, TerminalId};
use station_ports::terminal_admin::{TerminalAdmin, TerminalCommand};

#[derive(Default)]
struct Inner {
    received: Vec<(TerminalId, TerminalCommand)>,
    offline: HashSet<TerminalId>,
    rejecting: HashSet<TerminalId>,
}

/// Quản trị giả. Bản sao dùng chung cùng nhật ký.
#[derive(Clone, Default)]
pub struct FakeTerminalAdmin {
    inner: Arc<Mutex<Inner>>,
}

impl FakeTerminalAdmin {
    /// Mới, chưa nhận gì.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Máy `terminal` tắt (lệnh trả `Unavailable`, thử lại được) hay bật.
    pub fn set_offline(&self, terminal: &TerminalId, offline: bool) {
        let mut inner = self.lock();
        if offline {
            inner.offline.insert(terminal.clone());
        } else {
            inner.offline.remove(terminal);
        }
    }

    /// Máy `terminal` từ chối mọi lệnh (`Rejected`, thử lại cũng vô ích).
    pub fn set_rejecting(&self, terminal: &TerminalId, rejecting: bool) {
        let mut inner = self.lock();
        if rejecting {
            inner.rejecting.insert(terminal.clone());
        } else {
            inner.rejecting.remove(terminal);
        }
    }

    /// Mọi lệnh đã nhận (cả máy), theo thứ tự.
    #[must_use]
    pub fn received(&self) -> Vec<(TerminalId, TerminalCommand)> {
        self.lock().received.clone()
    }

    /// Các lệnh một máy đã nhận.
    #[must_use]
    pub fn commands_for(&self, terminal: &TerminalId) -> Vec<TerminalCommand> {
        self.lock()
            .received
            .iter()
            .filter(|(id, _)| id == terminal)
            .map(|(_, command)| command.clone())
            .collect()
    }

    /// Xóa nhật ký.
    pub fn clear(&self) {
        self.lock().received.clear();
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl TerminalAdmin for FakeTerminalAdmin {
    fn apply(&self, terminal: &TerminalId, command: &TerminalCommand) -> PortResult<()> {
        let mut inner = self.lock();
        if inner.offline.contains(terminal) {
            return Err(PortError::unavailable(format!(
                "máy {} tắt (giả)",
                terminal.as_str()
            )));
        }
        if inner.rejecting.contains(terminal) {
            return Err(PortError::rejected(format!(
                "máy {} từ chối (giả)",
                terminal.as_str()
            )));
        }
        inner.received.push((terminal.clone(), command.clone()));
        Ok(())
    }
}
