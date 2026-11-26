//! `FakeTerminalAdmin`: máy chấm công giả cho đường quản trị. Ghi lại các lệnh nhận được, giữ TRẠNG THÁI của từng máy giả (người, thẻ theo số thẻ,
//! mặt theo mã nhân viên) giống máy thật, và giả lập máy tắt, từ chối, sai tài khoản.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};

use station_core::{PortError, PortResult, TerminalId};
use station_ports::master_data_source::FaceSource;
use station_ports::terminal_admin::{TerminalAdmin, TerminalCommand};

/// Trạng thái của một máy chấm công giả sau các lệnh đã nhận. Theo tài liệu ISAPI của máy thật:
/// thẻ khóa theo SỐ THẺ (thêm thẻ đã có thì đổi chủ), mặt khóa theo MÃ NHÂN VIÊN (mỗi người một mặt), xóa người thì xóa luôn thẻ và mặt của họ,
/// xóa thứ không có không phải lỗi, thêm thẻ hoặc mặt cho người chưa có thì bị từ chối.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceState {
    /// Người trên máy: mã nhân viên -> tên.
    pub people: BTreeMap<String, String>,
    /// Thẻ trên máy: số thẻ -> mã nhân viên của chủ thẻ.
    pub cards: BTreeMap<String, String>,
    /// Mặt trên máy: mã nhân viên -> nguồn ảnh đã đẩy.
    pub faces: BTreeMap<String, FaceSource>,
}

impl DeviceState {
    /// Các số thẻ của một người (đã sắp).
    #[must_use]
    pub fn cards_of(&self, employee_no: &str) -> Vec<String> {
        self.cards
            .iter()
            .filter(|(_, owner)| owner.as_str() == employee_no)
            .map(|(card, _)| card.clone())
            .collect()
    }

    fn apply(&mut self, command: &TerminalCommand) -> PortResult<()> {
        match command {
            TerminalCommand::UpsertPerson {
                employee_no, name, ..
            } => {
                self.people.insert(employee_no.clone(), name.clone());
            }
            TerminalCommand::DeletePerson { employee_no } => {
                self.people.remove(employee_no);
                self.cards.retain(|_, owner| owner != employee_no);
                self.faces.remove(employee_no);
            }
            TerminalCommand::UpsertCard {
                employee_no,
                card_no,
            } => {
                if !self.people.contains_key(employee_no) {
                    return Err(PortError::rejected(format!(
                        "chưa có người {employee_no} để thêm thẻ (giả)"
                    )));
                }
                self.cards.insert(card_no.clone(), employee_no.clone());
            }
            TerminalCommand::DeleteCard { card_no } => {
                self.cards.remove(card_no);
            }
            TerminalCommand::DeleteAllCards { employee_no } => {
                self.cards.retain(|_, owner| owner != employee_no);
            }
            TerminalCommand::UpsertFace { employee_no, image } => {
                if !self.people.contains_key(employee_no) {
                    return Err(PortError::rejected(format!(
                        "chưa có người {employee_no} để thêm mặt (giả)"
                    )));
                }
                self.faces.insert(employee_no.clone(), image.clone());
            }
            TerminalCommand::DeleteFace { employee_no } => {
                self.faces.remove(employee_no);
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Inner {
    received: Vec<(TerminalId, TerminalCommand)>,
    offline: HashSet<TerminalId>,
    /// Máy sẽ tắt sau chừng này lệnh thành công nữa (giả lập máy tắt GIỮA chuỗi lệnh).
    offline_after: HashMap<TerminalId, usize>,
    rejecting: HashSet<TerminalId>,
    unauthorized: HashSet<TerminalId>,
    attempts: Vec<TerminalId>,
    devices: HashMap<TerminalId, DeviceState>,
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
            inner.offline_after.remove(terminal);
        }
    }

    /// Máy `terminal` tắt sau `successes` lệnh thành công nữa (giả lập máy tắt giữa chuỗi lệnh của một người). `set_offline(.., false)` hủy.
    pub fn set_offline_after(&self, terminal: &TerminalId, successes: usize) {
        self.lock()
            .offline_after
            .insert(terminal.clone(), successes);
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

    /// Máy `terminal` từ chối tài khoản (`Unauthorized`, như sai hoặc bị khoá mật khẩu).
    pub fn set_unauthorized(&self, terminal: &TerminalId, unauthorized: bool) {
        let mut inner = self.lock();
        if unauthorized {
            inner.unauthorized.insert(terminal.clone());
        } else {
            inner.unauthorized.remove(terminal);
        }
    }

    /// Số lần máy `terminal` bị gọi (kể cả lần bị từ chối hoặc tắt).
    #[must_use]
    pub fn attempts_for(&self, terminal: &TerminalId) -> usize {
        self.lock()
            .attempts
            .iter()
            .filter(|id| *id == terminal)
            .count()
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

    /// Trạng thái hiện tại của máy giả `terminal` (rỗng nếu chưa nhận lệnh nào).
    #[must_use]
    pub fn device(&self, terminal: &TerminalId) -> DeviceState {
        self.lock()
            .devices
            .get(terminal)
            .cloned()
            .unwrap_or_default()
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
        inner.attempts.push(terminal.clone());
        if inner.unauthorized.contains(terminal) {
            return Err(PortError::unauthorized(format!(
                "máy {} từ chối tài khoản (giả)",
                terminal.as_str()
            )));
        }
        if let Some(left) = inner.offline_after.get(terminal).copied() {
            if left == 0 {
                inner.offline.insert(terminal.clone());
                inner.offline_after.remove(terminal);
            } else {
                inner.offline_after.insert(terminal.clone(), left - 1);
            }
        }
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
        inner
            .devices
            .entry(terminal.clone())
            .or_default()
            .apply(command)?;
        inner.received.push((terminal.clone(), command.clone()));
        Ok(())
    }
}
