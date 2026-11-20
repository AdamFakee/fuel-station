//! Unit test của port `PumpDriver`: bản giả mô phỏng bộ số (nhớ lệnh đã nhận, trả lời theo kịch bản).

use station_core::{ErrorKind, PortError};

use super::*;

/// Bộ số giả: ACK mọi lệnh, trừ khi `reject_allow` (từ chối `AllowOn`).
struct FakeDriver {
    received: Vec<DriverCommand>,
    reject_allow: bool,
}

impl PumpDriver for FakeDriver {
    fn send(&mut self, command: DriverCommand) -> PortResult<DriverReply> {
        self.received.push(command);
        match command {
            DriverCommand::AllowOn if self.reject_allow => {
                Err(PortError::rejected("bộ số từ chối 0x02"))
            }
            DriverCommand::ReadStatus => Ok(DriverReply::Status {
                state: DriverState::Waiting,
                dispensed: Ml(0),
                sale_seq: 49,
            }),
            DriverCommand::RemoteOn
            | DriverCommand::RemoteOff
            | DriverCommand::AllowOn
            | DriverCommand::AllowOff
            | DriverCommand::SetLimit(_) => Ok(DriverReply::Ack(command)),
        }
    }
}

/// lệnh thành công trả ACK đúng lệnh vừa gửi; đọc trạng thái trả `Status`
#[test]
fn acks_commands_and_reports_status() {
    let mut driver = FakeDriver {
        received: Vec::new(),
        reject_allow: false,
    };
    let port: &mut dyn PumpDriver = &mut driver;

    let ack = port.send(DriverCommand::RemoteOn).expect("không lỗi");
    let status = port.send(DriverCommand::ReadStatus).expect("không lỗi");

    assert_eq!(ack, DriverReply::Ack(DriverCommand::RemoteOn));
    assert_eq!(
        status,
        DriverReply::Status {
            state: DriverState::Waiting,
            dispensed: Ml(0),
            sale_seq: 49
        }
    );
}

/// bộ số từ chối thì là `Rejected` (không thử lại cũng vô ích), khác với mất liên lạc
#[test]
fn rejection_is_not_retryable() {
    let mut driver = FakeDriver {
        received: Vec::new(),
        reject_allow: true,
    };

    let error = driver.send(DriverCommand::AllowOn).expect_err("bị từ chối");

    assert_eq!(error.kind(), ErrorKind::Rejected);
    assert!(!error.is_retryable());
}

/// lệnh được gửi đúng thứ tự người gọi đưa ra
#[test]
fn records_commands_in_the_order_sent() {
    let mut driver = FakeDriver {
        received: Vec::new(),
        reject_allow: false,
    };

    for command in [
        DriverCommand::RemoteOn,
        DriverCommand::AllowOn,
        DriverCommand::SetLimit(Ml(500_000)),
    ] {
        driver.send(command).expect("không lỗi");
    }

    assert_eq!(
        driver.received,
        vec![
            DriverCommand::RemoteOn,
            DriverCommand::AllowOn,
            DriverCommand::SetLimit(Ml(500_000)),
        ]
    );
}
