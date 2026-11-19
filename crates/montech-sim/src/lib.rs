//! Bộ giả lập một bộ số Montech: nhận khung byte, trả khung byte.
//! Dùng để phát triển và test mà chưa có cột bơm thật.
//!
//! ⚠️ Mọi hành vi mà tài liệu Montech không nêu đều là GIẢ ĐỊNH của bộ giả lập
//! (đối chiếu với dữ liệu thật ở `docs/02-montech-protocol.md` mục 7 và `docs/04-architecture.md` mục 6;
//! dữ liệu thật cho thấy chưa đặt lít vẫn bơm được với mặc định 50 000 000 ml). Các giả định:
//! - Sau khi `Finished`, trụ về `Idle` khi nhận lệnh khoá (`AllowPump` OFF) hoặc đặt lít mới.
//! - Chưa đặt lít (`limit = 0`) thì chế độ điều khiển từ xa không cho bơm.
//! - Khi chế độ điều khiển từ xa OFF (thủ công), bóp cò là bơm không giới hạn.

use montech_codec::{
    Ack, DeviceState, Header, Request, Response, StatusExtReport, StatusReport, decode_request,
    encode_response,
};

/// Mã status khi lệnh bị từ chối (theo từng lệnh trong tài liệu).
const FAIL_REMOTE: u8 = 0x01;
const FAIL_ALLOW: u8 = 0x02;
const FAIL_LIMIT: u8 = 0x03;
const FAIL_PRINT: u8 = 0x05;

#[derive(Debug)]
pub struct SimPump {
    serial: u32,
    remote: bool,
    allowed: bool,
    limit_ml: u32,
    dispensed_ml: u32,
    seq: u32,
    total_ml: u32,
    state: DeviceState,
    trigger: bool,
    flow_ml_per_s: u32,
    unit_price: u32,
}

impl SimPump {
    pub fn new(serial: u32) -> Self {
        Self {
            serial,
            remote: false,
            allowed: false,
            limit_ml: 0,
            dispensed_ml: 0,
            seq: 0,
            total_ml: 0,
            state: DeviceState::Idle,
            trigger: false,
            flow_ml_per_s: 1_000,
            unit_price: 20_000,
        }
    }

    // ----- mô phỏng thế giới vật lý -----

    /// Tài xế bóp / nhả cò.
    pub fn set_trigger(&mut self, pressed: bool) {
        self.trigger = pressed;
    }

    /// Mất điện rồi có điện lại: bộ số quay về chế độ thủ công (giả định).
    pub fn power_cycle(&mut self) {
        self.remote = false;
        self.allowed = false;
        self.trigger = false;
        self.state = DeviceState::Idle;
    }

    /// Thời gian trôi `ms` mili-giây.
    pub fn tick(&mut self, ms: u32) {
        if self.state == DeviceState::Idle && self.trigger && self.can_start() {
            self.dispensed_ml = 0;
            self.state = DeviceState::Pumping;
        }
        if self.state != DeviceState::Pumping {
            return;
        }
        if !self.trigger {
            self.finish();
            return;
        }
        let cap = if self.remote { self.limit_ml } else { u32::MAX };
        let step = u64::from(self.flow_ml_per_s) * u64::from(ms) / 1_000;
        let next = u64::from(self.dispensed_ml) + step;
        if next >= u64::from(cap) {
            self.dispensed_ml = cap;
            self.finish();
        } else {
            self.dispensed_ml = next as u32;
        }
    }

    fn can_start(&self) -> bool {
        if self.remote {
            self.allowed && self.limit_ml > 0
        } else {
            true
        }
    }

    fn finish(&mut self) {
        self.state = DeviceState::Finished;
        self.seq += 1;
        self.total_ml = self.total_ml.saturating_add(self.dispensed_ml);
    }

    // ----- quan sát (cho test) -----

    pub fn state(&self) -> DeviceState {
        self.state
    }

    pub fn is_remote(&self) -> bool {
        self.remote
    }

    pub fn is_allowed(&self) -> bool {
        self.allowed
    }

    pub fn dispensed_ml(&self) -> u32 {
        self.dispensed_ml
    }

    // ----- giao tiếp RS-485 -----

    /// Nhận một khung. `None` nghĩa là bộ số im lặng (sai khung, sai serial).
    pub fn handle(&mut self, request_bytes: &[u8]) -> Option<Vec<u8>> {
        let (header, request) = decode_request(request_bytes).ok()?;
        if header.serial != self.serial {
            return None;
        }
        let response = self.apply(header, request);
        Some(encode_response(&response))
    }

    fn apply(&mut self, header: Header, request: Request) -> Response {
        let ack = |cmd: u8, ok: bool, fail_code: u8| {
            Response::Ack(Ack {
                cmd,
                header,
                status: if ok { 0 } else { fail_code },
            })
        };

        match request {
            Request::RemoteControl { on } => {
                self.remote = on;
                self.allowed = false;
                if self.state == DeviceState::Pumping {
                    self.finish();
                }
                ack(0x01, true, FAIL_REMOTE)
            }
            Request::AllowPump { allow } => {
                if !self.remote {
                    return ack(0x02, false, FAIL_ALLOW);
                }
                self.allowed = allow;
                if !allow {
                    if self.state == DeviceState::Pumping {
                        self.finish();
                    }
                    if self.state == DeviceState::Finished {
                        self.state = DeviceState::Idle;
                        self.dispensed_ml = 0;
                    }
                }
                ack(0x02, true, FAIL_ALLOW)
            }
            Request::SetLimitMl(ml) => {
                if !self.remote || self.state == DeviceState::Pumping {
                    return ack(0x03, false, FAIL_LIMIT);
                }
                self.limit_ml = ml;
                self.state = DeviceState::Idle;
                self.dispensed_ml = 0;
                ack(0x03, true, FAIL_LIMIT)
            }
            Request::PrintBill => ack(0x05, self.remote, FAIL_PRINT),
            Request::ReadStatus => Response::Status(self.report(header)),
            Request::ReadStatusExt => Response::StatusExt(StatusExtReport {
                base: self.report(header),
                amount: (u64::from(self.dispensed_ml) * u64::from(self.unit_price) / 1_000) as u32,
                unit_price: self.unit_price,
                total_volume: self.total_ml,
                total_amount: (u64::from(self.total_ml) * u64::from(self.unit_price) / 1_000)
                    as u32,
            }),
        }
    }

    fn report(&self, header: Header) -> StatusReport {
        StatusReport {
            header,
            limit_ml: self.limit_ml,
            dispensed_ml: self.dispensed_ml,
            seq: self.seq,
            state: self.state,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use montech_codec::{decode_response, encode_request};

    const SERIAL: u32 = 1234;
    const HEADER: Header = Header {
        serial: SERIAL,
        epoch: 1_700_000_000,
    };

    fn send(pump: &mut SimPump, request: Request) -> Response {
        let reply = pump
            .handle(&encode_request(HEADER, &request))
            .expect("bộ số phải trả lời");
        decode_response(&reply).unwrap()
    }

    fn is_ok(response: Response) -> bool {
        matches!(response, Response::Ack(a) if a.is_ok())
    }

    fn status(pump: &mut SimPump) -> StatusReport {
        match send(pump, Request::ReadStatus) {
            Response::Status(s) => s,
            other => panic!("mong đợi Status, nhận {other:?}"),
        }
    }

    fn enable(pump: &mut SimPump, limit_ml: u32) {
        assert!(is_ok(send(pump, Request::RemoteControl { on: true })));
        assert!(is_ok(send(pump, Request::SetLimitMl(limit_ml))));
        assert!(is_ok(send(pump, Request::AllowPump { allow: true })));
    }

    #[test]
    fn commands_need_remote_control_first() {
        let mut pump = SimPump::new(SERIAL);
        assert!(!is_ok(send(&mut pump, Request::AllowPump { allow: true })));
        assert!(!is_ok(send(&mut pump, Request::SetLimitMl(1_000))));
        assert!(is_ok(send(&mut pump, Request::RemoteControl { on: true })));
        assert!(is_ok(send(&mut pump, Request::SetLimitMl(1_000))));
    }

    #[test]
    fn pumps_until_limit_then_finishes() {
        let mut pump = SimPump::new(SERIAL);
        enable(&mut pump, 3_000);
        pump.set_trigger(true);

        pump.tick(1_000);
        let s = status(&mut pump);
        assert_eq!(s.state, DeviceState::Pumping);
        assert_eq!(s.dispensed_ml, 1_000);

        pump.tick(5_000);
        let s = status(&mut pump);
        assert_eq!(s.state, DeviceState::Finished);
        assert_eq!(s.dispensed_ml, 3_000);
        assert_eq!(s.seq, 1);
    }

    #[test]
    fn releasing_trigger_finishes_early() {
        let mut pump = SimPump::new(SERIAL);
        enable(&mut pump, 10_000);
        pump.set_trigger(true);
        pump.tick(2_000);
        pump.set_trigger(false);
        pump.tick(100);
        let s = status(&mut pump);
        assert_eq!(s.state, DeviceState::Finished);
        assert_eq!(s.dispensed_ml, 2_000);
    }

    #[test]
    fn locked_pump_does_not_dispense() {
        let mut pump = SimPump::new(SERIAL);
        send(&mut pump, Request::RemoteControl { on: true });
        pump.set_trigger(true);
        pump.tick(2_000);
        assert_eq!(status(&mut pump).state, DeviceState::Idle);
    }

    #[test]
    fn lock_after_finish_returns_to_idle() {
        let mut pump = SimPump::new(SERIAL);
        enable(&mut pump, 1_000);
        pump.set_trigger(true);
        pump.tick(2_000);
        assert_eq!(status(&mut pump).state, DeviceState::Finished);

        assert!(is_ok(send(&mut pump, Request::AllowPump { allow: false })));
        let s = status(&mut pump);
        assert_eq!(s.state, DeviceState::Idle);
        assert_eq!(s.dispensed_ml, 0);
    }

    #[test]
    fn extended_status_reports_totals() {
        let mut pump = SimPump::new(SERIAL);
        enable(&mut pump, 2_000);
        pump.set_trigger(true);
        pump.tick(5_000);
        match send(&mut pump, Request::ReadStatusExt) {
            Response::StatusExt(e) => {
                assert_eq!(e.total_volume, 2_000);
                assert_eq!(e.base.dispensed_ml, 2_000);
            }
            other => panic!("mong đợi StatusExt, nhận {other:?}"),
        }
    }

    #[test]
    fn wrong_serial_or_garbage_gets_no_reply() {
        let mut pump = SimPump::new(SERIAL);
        let other = Header {
            serial: 9999,
            epoch: 0,
        };
        assert!(
            pump.handle(&encode_request(other, &Request::ReadStatus))
                .is_none()
        );
        assert!(pump.handle(&[0x01, 0x02, 0x03]).is_none());
    }
}
