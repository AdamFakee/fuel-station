//! `SimPump`: bộ số giả nhận lệnh và trả phản hồi như bộ số Montech, kèm [`PumpHandle`] để test điều khiển "người bơm".
//!
//! # Mô hình
//! - `RemoteOn` bật điều khiển từ xa; `AllowOn` và `SetLimit` chỉ có hiệu lực (và chỉ được nhận) khi điều khiển từ xa đang bật.
//! - `AllowOff` cắt van: nếu đang bơm thì lần bơm kết thúc (`Finished`).
//! - Trạng thái `Finished` được giữ tới lần bơm kế tiếp (như thiết bị thật, xem `docs/02-montech-protocol.md` mục 7.3).
//! - Mỗi lần bắt đầu bơm, số thứ tự lần bơm tăng 1.
//!
//! # Điều khiển từ test (`PumpHandle`)
//! `pull_trigger` (bóp cò; chỉ bơm được khi van đã cho phép), `dispense(ml)`, `release_trigger`, `start_external_pumping` (bơm khi chưa được phép),
//! và các công tắc lỗi: `set_offline`, `reject_set_limit`, `reject_allow_off`.

use std::sync::{Arc, Mutex};

use station_core::{Ml, PortError, PortResult};
use station_ports::pump_driver::{DriverCommand, DriverReply, DriverState, PumpDriver};

#[derive(Debug, Clone)]
struct Inner {
    remote_on: bool,
    allowed: bool,
    limit: Ml,
    status: DriverState,
    dispensed: Ml,
    sale_seq: u32,
    offline: bool,
    reject_set_limit: bool,
    reject_allow_off: bool,
    commands: Vec<DriverCommand>,
}

/// Ảnh chụp trạng thái bộ số giả.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PumpSnapshot {
    /// Điều khiển từ xa đang bật.
    pub remote_on: bool,
    /// Van đang cho phép bơm.
    pub allowed: bool,
    /// Lượng cài đặt.
    pub limit: Ml,
    /// Trạng thái vật lý.
    pub status: DriverState,
    /// Lượng đã bơm của lần hiện tại hoặc vừa xong.
    pub dispensed: Ml,
    /// Số thứ tự lần bơm.
    pub sale_seq: u32,
}

/// Bộ số giả, cài `PumpDriver`.
pub struct SimPump {
    inner: Arc<Mutex<Inner>>,
}

/// Đầu điều khiển của test. Bản sao dùng chung cùng bộ số.
#[derive(Clone)]
pub struct PumpHandle {
    inner: Arc<Mutex<Inner>>,
}

impl SimPump {
    /// Bộ số mới: khóa, rảnh, lượng bơm 0, số thứ tự lần bơm bắt đầu ở `first_seq`.
    #[must_use]
    pub fn new(first_seq: u32) -> (Self, PumpHandle) {
        let inner = Arc::new(Mutex::new(Inner {
            remote_on: false,
            allowed: false,
            limit: Ml(50_000_000), // mặc định của thiết bị thật
            status: DriverState::Waiting,
            dispensed: Ml(0),
            sale_seq: first_seq,
            offline: false,
            reject_set_limit: false,
            reject_allow_off: false,
            commands: Vec::new(),
        }));
        (
            Self {
                inner: Arc::clone(&inner),
            },
            PumpHandle { inner },
        )
    }
}

fn with<T>(inner: &Mutex<Inner>, work: impl FnOnce(&mut Inner) -> T) -> T {
    // Mutex chỉ bị hỏng nếu test đã panic; khi đó cứ lấy dữ liệu bên trong.
    let mut guard = inner
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    work(&mut guard)
}

impl PumpDriver for SimPump {
    fn send(&mut self, command: DriverCommand) -> PortResult<DriverReply> {
        with(&self.inner, |pump| {
            pump.commands.push(command);
            if pump.offline {
                return Err(PortError::timeout("bộ số giả không trả lời (offline)"));
            }
            match command {
                DriverCommand::RemoteOn => {
                    pump.remote_on = true;
                    Ok(DriverReply::Ack(command))
                }
                DriverCommand::RemoteOff => {
                    pump.remote_on = false;
                    Ok(DriverReply::Ack(command))
                }
                DriverCommand::AllowOn => {
                    if !pump.remote_on {
                        return Err(PortError::rejected("AllowOn khi chưa bật điều khiển từ xa"));
                    }
                    pump.allowed = true;
                    Ok(DriverReply::Ack(command))
                }
                DriverCommand::AllowOff => {
                    if pump.reject_allow_off {
                        return Err(PortError::rejected("bộ số từ chối AllowOff (giả lập)"));
                    }
                    pump.allowed = false;
                    if pump.status == DriverState::Pumping {
                        pump.status = DriverState::Finished; // cắt van thì lần bơm kết thúc
                    }
                    Ok(DriverReply::Ack(command))
                }
                DriverCommand::SetLimit(limit) => {
                    if !pump.remote_on || pump.reject_set_limit {
                        return Err(PortError::rejected("bộ số từ chối SetLimit"));
                    }
                    pump.limit = limit;
                    Ok(DriverReply::Ack(command))
                }
                DriverCommand::ReadStatus => Ok(DriverReply::Status {
                    state: pump.status,
                    dispensed: pump.dispensed,
                    sale_seq: pump.sale_seq,
                }),
            }
        })
    }
}

impl PumpHandle {
    /// Một đầu điều khiển mới dùng chung bộ số này (khi hệ thống dựng lại kênh điều khiển của trụ).
    #[must_use]
    pub fn new_driver(&self) -> SimPump {
        SimPump {
            inner: Arc::clone(&self.inner),
        }
    }

    /// Bóp cò: bắt đầu một lần bơm nếu van đang cho phép. Trả `true` nếu bơm bắt đầu.
    pub fn pull_trigger(&self) -> bool {
        with(&self.inner, |pump| {
            if !pump.allowed || pump.status == DriverState::Pumping {
                return false;
            }
            pump.status = DriverState::Pumping;
            pump.dispensed = Ml(0);
            pump.sale_seq += 1;
            true
        })
    }

    /// Bơm thêm `ml`. Chạm lượng cài đặt thì dừng ở đó và lần bơm kết thúc.
    pub fn dispense(&self, ml: u64) {
        with(&self.inner, |pump| {
            if pump.status != DriverState::Pumping {
                return;
            }
            pump.dispensed = Ml(pump.dispensed.0.saturating_add(ml).min(pump.limit.0));
            if pump.dispensed.0 >= pump.limit.0 {
                pump.status = DriverState::Finished;
            }
        });
    }

    /// Nhả cò: lần bơm đang chạy kết thúc.
    pub fn release_trigger(&self) {
        with(&self.inner, |pump| {
            if pump.status == DriverState::Pumping {
                pump.status = DriverState::Finished;
            }
        });
    }

    /// Có người bơm khi van **chưa** được phép (bơm ngoài hệ thống, bộ số khởi động lại về thủ công...).
    pub fn start_external_pumping(&self, ml: u64) {
        with(&self.inner, |pump| {
            pump.status = DriverState::Pumping;
            pump.dispensed = Ml(ml);
            pump.sale_seq += 1;
        });
    }

    /// Bộ số không trả lời (rút cáp, mất nguồn).
    pub fn set_offline(&self, offline: bool) {
        with(&self.inner, |pump| pump.offline = offline);
    }

    /// Bộ số từ chối lệnh `SetLimit` (mở khóa thất bại).
    pub fn reject_set_limit(&self, reject: bool) {
        with(&self.inner, |pump| pump.reject_set_limit = reject);
    }

    /// Bộ số từ chối lệnh `AllowOff` (khóa thất bại: van kẹt).
    pub fn reject_allow_off(&self, reject: bool) {
        with(&self.inner, |pump| pump.reject_allow_off = reject);
    }

    /// Mọi lệnh đã nhận, theo thứ tự (kể cả lệnh đọc trạng thái).
    #[must_use]
    pub fn commands(&self) -> Vec<DriverCommand> {
        with(&self.inner, |pump| pump.commands.clone())
    }

    /// Các lệnh điều khiển đã nhận (bỏ lệnh đọc trạng thái).
    #[must_use]
    pub fn control_commands(&self) -> Vec<DriverCommand> {
        self.commands()
            .into_iter()
            .filter(|command| *command != DriverCommand::ReadStatus)
            .collect()
    }

    /// Xóa lịch sử lệnh (để kiểm phần sau mốc nào đó).
    pub fn clear_commands(&self) {
        with(&self.inner, |pump| pump.commands.clear());
    }

    /// Ảnh chụp trạng thái hiện tại.
    #[must_use]
    pub fn snapshot(&self) -> PumpSnapshot {
        with(&self.inner, |pump| PumpSnapshot {
            remote_on: pump.remote_on,
            allowed: pump.allowed,
            limit: pump.limit,
            status: pump.status,
            dispensed: pump.dispensed,
            sale_seq: pump.sale_seq,
        })
    }
}
