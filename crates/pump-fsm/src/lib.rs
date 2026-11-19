//! State machine (FSM) của MỘT cột bơm. Logic thuần: không serial, không mạng, không đồng hồ.
//!
//! Cách dùng: bên ngoài đưa **sự kiện** (`Event`) vào, FSM trả về **hành động** (`Action`)
//! mà bên ngoài phải thực hiện (gửi lệnh RS-485, ghi giao dịch, cảnh báo).
//! Nhờ tách như vậy, mọi nhánh đều test được bằng `cargo test` mà không cần cột bơm.
//!
//! ```text
//!            Authorized            EnableDone         Device(Pumping)
//!   Locked ───────────▶ Enabling ───────────▶ Ready ───────────────▶ Pumping
//!     ▲                    │                    │                       │
//!     │ LockDone           │ EnableFailed       │ Timeout / Cancel      │ Device(Finished) / Cancel / Lost
//!     │                    ▼                    ▼                       ▼
//!     └───────────────── Locking ◀───────────────┴───────────────────────┘
//!                          │ LockFailed
//!                          ▼
//!                       Faulted ──Retry──▶ Locking
//! ```

use std::mem;

pub const DEFAULT_READY_TIMEOUT_MS: u32 = 60_000;

/// Trạng thái phần cứng do bộ số / cảm biến lưu lượng báo về qua RS-485
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceState {
    /// Mới khởi động / cấp điện, đang kiểm tra kết nối với cảm biến và van
    Init,
    /// Đang rảnh rỗi (cò vòi đang gác, không có dòng chảy)
    Idle,
    /// Cò vòi đang bóp, cánh quạt lưu lượng đang quay, xăng đang chảy
    Pumping,
    /// Đã dừng dòng chảy / chốt số liệu phiên bơm thành công
    Finished,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// Mặc định: van khoá, không cho phép bơm.
    Locked,
    /// Đang gửi lệnh mở khoá qua RS-485, chờ phản hồi từ bo mạch van.
    Enabling {
        limit_ml: u32, // Hạn mức tối đa được phép bơm trong phiên này (ml)
    },
    /// Đã mở khoá thành công, van sẵn sàng, chờ bóp cò vòi bơm.
    Ready {
        limit_ml: u32, // Hạn mức tối đa (ml)
        idle_ms: u32,  // Thời gian chờ bóp cò (ms) - dùng để đếm giờ timeout
    },
    /// Cò đang bóp, xăng đang thực sự chảy vào bình chứa.
    Pumping {
        limit_ml: u32,     // Hạn mức tối đa (ml)
        dispensed_ml: u32, // Số lượng xăng thực tế đã bơm được tính đến hiện tại (ml)
    },
    /// Bơm xong hoặc bị huỷ, đang gửi lệnh khoá van lại qua RS-485.
    Locking,
    /// Dừng khẩn cấp / Cô lập sự cố: Lỗi cơ khí van không khoá được!
    /// Cột xăng lập tức ngừng phục vụ để chống tràn và hoả hoạn.
    Faulted {
        reason: String, // Lý do sự cố
    },
}

/// Mọi sự kiện từ thế giới bên ngoài (Server, Phần cứng van, Cảm biến lưu lượng, Đồng hồ)
/// gửi vào để FSM xử lý chuyển trạng thái.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    // --- 1. Sự kiện từ Server / Hệ thống thanh toán ---
    /// Server xác thực thành công, cho phép mở van bơm tối đa `limit_ml` (ml)
    Authorized { limit_ml: u32 },
    /// Lệnh huỷ phiên bơm (khách nhấn huỷ hoặc server yêu cầu dừng)
    Cancel,

    // --- 2. Sự kiện phản hồi từ Bo mạch điều khiển Van (RS-485) ---
    /// Bo mạch van báo: Đã mở van thành công
    EnableDone,
    /// Bo mạch van báo: Lỗi, không mở được van
    EnableFailed,
    /// Bo mạch van báo: Đã đóng khoá van thành công
    LockDone,
    /// Bo mạch van báo: Lỗi kẹt cơ khí, không khoá được van!
    LockFailed,
    /// Lệnh can thiệp thử khoá lại van sau sự cố
    Retry,

    // --- 3. Sự kiện từ Cảm biến đo lưu lượng & Cò vòi bơm ---
    /// Gói tin định kỳ do cảm biến gửi về (mỗi 100-200ms)
    Device {
        state: DeviceState, // Trạng thái vật lý: đang rảnh, đang bơm, hay đã xong
        dispensed_ml: u32,  // Số ml xăng thực tế đã chảy qua vòi
        seq: u32,           // Mã số gói tin tuần tự (chống xử lý trùng dữ liệu)
    },
    /// Đứt cáp truyền thông / mất nguồn điện cảm biến khi đang vận hành
    DeviceLost,

    // --- 4. Sự kiện Nhịp tim thời gian (Timer) ---
    /// Nhịp đếm thời gian trôi qua (ms) để kích hoạt timeout khi chờ quá lâu
    Tick { elapsed_ms: u32 },
}

/// Kết quả chốt lại của một phiên giao dịch (để lưu vào Database hoặc gửi lên Server)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Bơm thành công trọn vẹn (kèm số ml thực tế và mã giao dịch)
    Completed { dispensed_ml: u32, seq: u32 },
    /// Bị ngắt giữa chừng do lỗi thiết bị hoặc mất kết nối (ghi nhận số ml đã kịp bơm)
    Aborted { dispensed_ml: u32 },
    /// Đã mở van nhưng hết thời gian chờ mà không ai bóp cò bơm
    TimedOut,
    /// Bị huỷ chủ động trước khi hoàn thành
    Cancelled,
    /// Mở van thất bại ngay từ đầu (không có giọt xăng nào chảy ra)
    EnableFailed,
}

/// Danh sách các mệnh lệnh (Side-effects) mà FSM yêu cầu tầng bên ngoài (Driver phần cứng, DB) thực thi
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// 1. Mệnh lệnh phần cứng: Mở van điện từ và nạp hạn mức xăng tối đa (ml)
    /// Tầng driver gửi qua RS-485. Khi xong sẽ bắn lại Event::EnableDone hoặc EnableFailed.
    EnablePump { limit_ml: u32 },
    /// 2. Mệnh lệnh phần cứng: Đóng chặt van điện từ lập tức
    /// Khi xong sẽ bắn lại Event::LockDone hoặc LockFailed.
    LockPump,
    /// 3. Mệnh lệnh dữ liệu: Lưu kết quả giao dịch vào Database / gửi lên Server trung tâm
    Record(Outcome),
    /// 4. Mệnh lệnh cảnh báo: Bắn thông báo lỗi đỏ / kích hoạt còi cảnh báo kỹ thuật
    Alert(String),
}

#[derive(Debug, Clone, Copy)]
pub struct Config {
    /// Mở khoá mà không bơm quá thời gian này thì tự khoá lại.
    pub ready_timeout_ms: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            ready_timeout_ms: DEFAULT_READY_TIMEOUT_MS,
        }
    }
}

/// Hàm chuyển trạng thái thuần: `(trạng thái cũ, sự kiện) -> (trạng thái mới, hành động)`.
pub fn transition(config: &Config, state: State, event: Event) -> (State, Vec<Action>) {
    use Action::{Alert, EnablePump, LockPump, Record};
    use State::{Enabling, Faulted, Locked, Locking, Pumping, Ready};

    match (state, event) {
        // --- Locked ---
        (Locked, Event::Authorized { limit_ml }) => {
            (Enabling { limit_ml }, vec![EnablePump { limit_ml }])
        }
        (
            Locked,
            Event::Device {
                state: DeviceState::Pumping,
                ..
            },
        ) => (
            Locked,
            vec![
                Alert("Phát hiện bơm khi cột đang khoá (ngoài hệ thống)".into()),
                LockPump,
            ],
        ),

        // --- Enabling ---
        (Enabling { limit_ml }, Event::EnableDone) => (
            Ready {
                limit_ml,
                idle_ms: 0,
            },
            vec![],
        ),
        (Enabling { .. }, Event::EnableFailed) => (
            Locking,
            vec![
                Record(Outcome::EnableFailed),
                Alert("Không mở khoá được cột bơm".into()),
                LockPump,
            ],
        ),

        // --- Ready ---
        (Ready { limit_ml, idle_ms }, Event::Tick { elapsed_ms }) => {
            let idle_ms = idle_ms.saturating_add(elapsed_ms);
            if idle_ms >= config.ready_timeout_ms {
                (Locking, vec![Record(Outcome::TimedOut), LockPump])
            } else {
                (Ready { limit_ml, idle_ms }, vec![])
            }
        }
        (
            Ready { limit_ml, .. },
            Event::Device {
                state: DeviceState::Pumping,
                dispensed_ml,
                ..
            },
        ) => (
            Pumping {
                limit_ml,
                dispensed_ml,
            },
            vec![],
        ),
        // Bơm nhanh đến mức ta chưa kịp thấy trạng thái "đang bơm".
        (
            Ready { .. },
            Event::Device {
                state: DeviceState::Finished,
                dispensed_ml,
                seq,
            },
        ) if dispensed_ml > 0 => (
            Locking,
            vec![Record(Outcome::Completed { dispensed_ml, seq }), LockPump],
        ),
        (Ready { .. }, Event::Cancel) => (Locking, vec![Record(Outcome::Cancelled), LockPump]),
        (Ready { .. } | Enabling { .. }, Event::DeviceLost) => (
            Locking,
            vec![
                Record(Outcome::Aborted { dispensed_ml: 0 }),
                Alert("Mất kết nối bộ số".into()),
                LockPump,
            ],
        ),

        // --- Pumping ---
        (
            Pumping { limit_ml, .. },
            Event::Device {
                state: DeviceState::Pumping,
                dispensed_ml,
                ..
            },
        ) => (
            Pumping {
                limit_ml,
                dispensed_ml,
            },
            vec![],
        ),
        (
            Pumping { .. },
            Event::Device {
                state: DeviceState::Finished,
                dispensed_ml,
                seq,
            },
        ) => (
            Locking,
            vec![Record(Outcome::Completed { dispensed_ml, seq }), LockPump],
        ),
        (Pumping { dispensed_ml, .. }, Event::Cancel) => (
            Locking,
            vec![Record(Outcome::Aborted { dispensed_ml }), LockPump],
        ),
        (Pumping { dispensed_ml, .. }, Event::DeviceLost) => (
            Locking,
            vec![
                Record(Outcome::Aborted { dispensed_ml }),
                Alert("Mất kết nối bộ số khi đang bơm".into()),
                LockPump,
            ],
        ),

        // --- Locking / Faulted ---
        (Locking, Event::LockDone) => (Locked, vec![]),
        (Locking, Event::LockFailed) => (
            Faulted {
                reason: "không khoá được cột bơm".into(),
            },
            vec![Alert("Không khoá được cột bơm, cần kiểm tra".into())],
        ),
        (Faulted { .. }, Event::Retry) => (Locking, vec![LockPump]),

        // Mọi cặp (trạng thái, sự kiện) còn lại: bỏ qua, giữ nguyên trạng thái.
        (state, _) => (state, vec![]),
    }
}

/// Vỏ mỏng giữ trạng thái hiện tại cho `transition`.
#[derive(Debug)]
pub struct Machine {
    config: Config,
    state: State,
}

impl Machine {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            state: State::Locked,
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn handle(&mut self, event: Event) -> Vec<Action> {
        // Lấy state ra (thay tạm bằng Locked), vì `transition` nhận state theo giá trị (move).
        let old = mem::replace(&mut self.state, State::Locked);
        let (new, actions) = transition(&self.config, old, event);
        self.state = new;
        actions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine() -> Machine {
        Machine::new(Config {
            ready_timeout_ms: 1_000,
        })
    }

    fn device(state: DeviceState, dispensed_ml: u32, seq: u32) -> Event {
        Event::Device {
            state,
            dispensed_ml,
            seq,
        }
    }

    /// Đưa máy đến trạng thái Ready.
    fn ready(limit_ml: u32) -> Machine {
        let mut m = machine();
        m.handle(Event::Authorized { limit_ml });
        m.handle(Event::EnableDone);
        assert_eq!(
            *m.state(),
            State::Ready {
                limit_ml,
                idle_ms: 0
            }
        );
        m
    }

    #[test]
    fn happy_path() {
        let mut m = machine();

        assert_eq!(
            m.handle(Event::Authorized { limit_ml: 3_000 }),
            vec![Action::EnablePump { limit_ml: 3_000 }]
        );
        assert_eq!(*m.state(), State::Enabling { limit_ml: 3_000 });

        assert!(m.handle(Event::EnableDone).is_empty());
        assert!(m.handle(device(DeviceState::Pumping, 500, 0)).is_empty());
        assert_eq!(
            *m.state(),
            State::Pumping {
                limit_ml: 3_000,
                dispensed_ml: 500
            }
        );

        assert!(m.handle(device(DeviceState::Pumping, 2_000, 0)).is_empty());

        let actions = m.handle(device(DeviceState::Finished, 3_000, 7));
        assert_eq!(
            actions,
            vec![
                Action::Record(Outcome::Completed {
                    dispensed_ml: 3_000,
                    seq: 7
                }),
                Action::LockPump
            ]
        );
        assert_eq!(*m.state(), State::Locking);

        assert!(m.handle(Event::LockDone).is_empty());
        assert_eq!(*m.state(), State::Locked);
    }

    #[test]
    fn ready_times_out_and_locks() {
        let mut m = ready(5_000);
        assert!(m.handle(Event::Tick { elapsed_ms: 600 }).is_empty());
        let actions = m.handle(Event::Tick { elapsed_ms: 600 });
        assert_eq!(
            actions,
            vec![Action::Record(Outcome::TimedOut), Action::LockPump]
        );
        assert_eq!(*m.state(), State::Locking);
    }

    #[test]
    fn enable_failure_locks_and_alerts() {
        let mut m = machine();
        m.handle(Event::Authorized { limit_ml: 1_000 });
        let actions = m.handle(Event::EnableFailed);
        assert!(actions.contains(&Action::Record(Outcome::EnableFailed)));
        assert!(actions.contains(&Action::LockPump));
        assert!(actions.iter().any(|a| matches!(a, Action::Alert(_))));
    }

    #[test]
    fn cancel_while_ready() {
        let mut m = ready(1_000);
        assert_eq!(
            m.handle(Event::Cancel),
            vec![Action::Record(Outcome::Cancelled), Action::LockPump]
        );
    }

    #[test]
    fn cancel_while_pumping_records_what_was_dispensed() {
        let mut m = ready(5_000);
        m.handle(device(DeviceState::Pumping, 1_200, 0));
        assert_eq!(
            m.handle(Event::Cancel),
            vec![
                Action::Record(Outcome::Aborted {
                    dispensed_ml: 1_200
                }),
                Action::LockPump
            ]
        );
    }

    #[test]
    fn device_lost_while_pumping_aborts_and_alerts() {
        let mut m = ready(5_000);
        m.handle(device(DeviceState::Pumping, 800, 0));
        let actions = m.handle(Event::DeviceLost);
        assert!(actions.contains(&Action::Record(Outcome::Aborted { dispensed_ml: 800 })));
        assert!(actions.contains(&Action::LockPump));
        assert!(actions.iter().any(|a| matches!(a, Action::Alert(_))));
    }

    #[test]
    fn fast_pump_finishes_before_we_saw_pumping() {
        let mut m = ready(5_000);
        let actions = m.handle(device(DeviceState::Finished, 2_000, 3));
        assert_eq!(
            actions,
            vec![
                Action::Record(Outcome::Completed {
                    dispensed_ml: 2_000,
                    seq: 3
                }),
                Action::LockPump
            ]
        );
    }

    #[test]
    fn stale_finished_with_zero_litres_is_ignored_while_ready() {
        let mut m = ready(5_000);
        assert!(m.handle(device(DeviceState::Finished, 0, 3)).is_empty());
        assert!(matches!(m.state(), State::Ready { .. }));
    }

    #[test]
    fn pumping_while_locked_raises_alert_and_locks() {
        let mut m = machine();
        let actions = m.handle(device(DeviceState::Pumping, 100, 0));
        assert!(actions.iter().any(|a| matches!(a, Action::Alert(_))));
        assert!(actions.contains(&Action::LockPump));
        assert_eq!(*m.state(), State::Locked);
    }

    #[test]
    fn lock_failure_goes_to_faulted_then_retry() {
        let mut m = ready(1_000);
        m.handle(Event::Cancel);
        let actions = m.handle(Event::LockFailed);
        assert!(matches!(m.state(), State::Faulted { .. }));
        assert!(actions.iter().any(|a| matches!(a, Action::Alert(_))));

        assert_eq!(m.handle(Event::Retry), vec![Action::LockPump]);
        assert_eq!(*m.state(), State::Locking);
    }

    #[test]
    fn irrelevant_events_are_ignored() {
        let mut m = machine();
        assert!(m.handle(Event::Cancel).is_empty());
        assert!(m.handle(Event::Tick { elapsed_ms: 10 }).is_empty());
        assert!(m.handle(Event::EnableDone).is_empty());
        assert_eq!(*m.state(), State::Locked);
    }
}
