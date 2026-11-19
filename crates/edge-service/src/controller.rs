//! Vòng lặp điều khiển một cột bơm: nhận ủy quyền, hỏi trạng thái định kỳ,
//! đưa sự kiện vào FSM và thực hiện các hành động FSM trả về.

use std::collections::VecDeque;
use std::time::Duration;

use montech_codec::DeviceState as WireState;
use pump_fsm::{Action, DeviceState, Event, Machine, Outcome};
use tokio::sync::mpsc;
use tokio::time::{MissedTickBehavior, interval};

use crate::link::PumpLink;
use crate::transport::Transport;

/// Hỏi hụt liên tiếp bấy nhiêu lần thì coi là mất kết nối bộ số.
const LOST_AFTER_MISSES: u32 = 3;

/// Mini Server đã xác nhận xe + tài xế và cho phép đổ tối đa `limit_ml`.
#[derive(Debug, Clone, Copy)]
pub struct Authorization {
    pub limit_ml: u32,
}

/// Thứ controller báo ra ngoài.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    Record(Outcome),
    Alert(String),
}

pub struct Controller<T> {
    link: PumpLink<T>,
    machine: Machine,
    poll_every: Duration,
}

impl<T: Transport> Controller<T> {
    pub fn new(link: PumpLink<T>, machine: Machine, poll_every: Duration) -> Self {
        Self {
            link,
            machine,
            poll_every,
        }
    }

    /// Chạy đến khi kênh `auth_rx` đóng.
    pub async fn run(
        mut self,
        mut auth_rx: mpsc::Receiver<Authorization>,
        out: mpsc::Sender<Output>,
    ) {
        // Khởi động: khoá chắc chắn cột bơm trước khi nhận việc.
        if self.link.lock().await.is_err() {
            let _ = out
                .send(Output::Alert(
                    "Không khoá được cột bơm lúc khởi động".into(),
                ))
                .await;
        }

        let mut ticker = interval(self.poll_every);
        ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let elapsed_ms = self.poll_every.as_millis() as u32;
        let mut missed = 0u32;

        loop {
            let mut events = VecDeque::new();

            tokio::select! {
                auth = auth_rx.recv() => match auth {
                    Some(a) => events.push_back(Event::Authorized { limit_ml: a.limit_ml }),
                    None => break,
                },
                _ = ticker.tick() => {
                    events.push_back(Event::Tick { elapsed_ms });
                    match self.link.read_status().await {
                        Ok(status) => {
                            missed = 0;
                            events.push_back(Event::Device {
                                state: map_state(status.state),
                                dispensed_ml: status.dispensed_ml,
                                seq: status.seq,
                            });
                        }
                        Err(_) => {
                            missed += 1;
                            if missed == LOST_AFTER_MISSES {
                                events.push_back(Event::DeviceLost);
                            }
                        }
                    }
                }
            }

            self.drain(events, &out).await;
        }
    }

    /// Xử lý hàng đợi sự kiện. Một hành động có thể sinh thêm sự kiện (VD: mở khoá xong
    /// thì có `EnableDone`), nên cứ lấy ra xử lý đến khi hết.
    async fn drain(&mut self, mut events: VecDeque<Event>, out: &mpsc::Sender<Output>) {
        while let Some(event) = events.pop_front() {
            for action in self.machine.handle(event) {
                match action {
                    Action::EnablePump { limit_ml } => {
                        let done = self.link.enable(limit_ml).await.is_ok();
                        events.push_back(if done {
                            Event::EnableDone
                        } else {
                            Event::EnableFailed
                        });
                    }
                    Action::LockPump => {
                        let done = self.link.lock().await.is_ok();
                        events.push_back(if done {
                            Event::LockDone
                        } else {
                            Event::LockFailed
                        });
                    }
                    Action::Record(outcome) => {
                        let _ = out.send(Output::Record(outcome)).await;
                    }
                    Action::Alert(message) => {
                        let _ = out.send(Output::Alert(message)).await;
                    }
                }
            }
        }
    }
}

fn map_state(state: WireState) -> DeviceState {
    match state {
        WireState::Init => DeviceState::Init,
        WireState::Idle => DeviceState::Idle,
        WireState::Pumping => DeviceState::Pumping,
        WireState::Finished => DeviceState::Finished,
    }
}
