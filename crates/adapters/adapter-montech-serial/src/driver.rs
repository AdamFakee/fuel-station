//! Cài `PumpDriver`: mã hóa lệnh bằng `montech-codec`, gửi qua [`Transport`], chỉ nhận phản hồi khớp serial, lệnh và epoch.
//!
//! # Một lần trao đổi
//! 1. Bỏ byte cũ còn sót trong bộ đệm nhận.
//! 2. Gửi khung (epoch lấy từ `Clock`, đơn vị giây Unix).
//! 3. Đọc, tách khung, và duyệt từng khung: bỏ echo, bỏ khung hỏng, bỏ phản hồi lạc (khác serial, epoch hoặc loại lệnh), nhận phản hồi khớp.
//! 4. Một lần đọc hết giờ mà chưa có phản hồi khớp thì `Timeout`.
//!
//! Adapter **không tự thử lại** (việc của lõi) và không biết khi nào nên mở khóa (chỉ làm theo lệnh).
//!
//! # Echo
//! Xem [`crate::echo`]. Trước lệnh điều khiển đầu tiên, adapter tự dò echo bằng một lệnh đọc (`probe_echo`).

use std::sync::Arc;

use montech_codec::{
    AckCommand, AckOutcome, FrameError, Header, PumpPermission, PumpState, RemoteControl, Reply,
    Request, decode_reply, encode_request,
};
use station_core::{DurationMs, Ml, PortError, PortResult};
use station_ports::clock::Clock;
use station_ports::pump_driver::{DriverCommand, DriverReply, DriverState, PumpDriver};

use crate::echo::{EchoState, FrameScanner, is_ambiguous_under_echo};
use crate::transport::Transport;

/// Thời gian chờ phản hồi mặc định (phần mềm hãng dùng 0,9 giây).
pub const DEFAULT_REPLY_TIMEOUT: DurationMs = DurationMs(900);

/// Điều khiển một bộ số Montech qua một [`Transport`]. Mỗi trụ một bản.
pub struct MontechPumpDriver<T: Transport> {
    transport: T,
    serial: u32,
    clock: Arc<dyn Clock>,
    reply_timeout: DurationMs,
    scanner: FrameScanner,
    echo: EchoState,
}

impl<T: Transport> MontechPumpDriver<T> {
    /// Tạo driver cho bộ số có serial `serial`. Không làm I/O.
    pub fn new(transport: T, serial: u32, clock: Arc<dyn Clock>) -> Self {
        Self {
            transport,
            serial,
            clock,
            reply_timeout: DEFAULT_REPLY_TIMEOUT,
            scanner: FrameScanner::default(),
            echo: EchoState::Unknown,
        }
    }

    /// Đổi thời gian chờ phản hồi.
    #[must_use]
    pub const fn with_reply_timeout(mut self, timeout: DurationMs) -> Self {
        self.reply_timeout = timeout;
        self
    }

    /// Dò echo bằng một lệnh đọc trạng thái: nhận về đúng khung mình vừa gửi thì bộ chuyển có echo.
    ///
    /// Gọi tự động trước lệnh điều khiển đầu tiên; gọi tay ở lúc khởi động cũng được.
    ///
    /// # Errors
    /// `Timeout` hoặc `Unavailable` nếu không liên lạc được với bộ số.
    pub fn probe_echo(&mut self) -> PortResult<bool> {
        if self.echo == EchoState::Unknown {
            self.echo = EchoState::Absent; // giả định không echo; `exchange` đổi thành Present nếu thấy
            self.exchange(Request::ReadExtendedStatus)?;
        }
        Ok(self.echo == EchoState::Present)
    }

    /// Epoch gửi kèm lệnh: giây Unix (UTC), bão hòa nếu vượt `u32`.
    fn epoch(&self) -> u32 {
        u32::try_from(self.clock.now().0 / 1000).unwrap_or(u32::MAX)
    }

    /// Gửi một lệnh đã đổi sang kiểu của codec và chờ phản hồi khớp.
    fn exchange(&mut self, request: Request) -> PortResult<Reply> {
        let header = Header {
            serial: self.serial,
            epoch: self.epoch(),
        };
        let frame = encode_request(header, request);

        self.transport.discard_input()?;
        self.scanner = FrameScanner::default();
        self.transport.write_all(&frame)?;

        loop {
            let chunk = self.transport.read(self.reply_timeout)?;
            if chunk.is_empty() {
                return Err(PortError::timeout(format!(
                    "bộ số {} không trả lời lệnh {request:?} trong {} ms",
                    self.serial, self.reply_timeout.0
                )));
            }
            self.scanner.push(&chunk);
            while let Some(received) = self.scanner.next_frame() {
                if let Some(reply) = self.accept(&received, &frame, header, request) {
                    return Ok(reply);
                }
            }
        }
    }

    /// Một khung nhận được có phải phản hồi của lệnh vừa gửi không. `None` là bỏ qua (echo, hỏng, lạc).
    fn accept(
        &mut self,
        received: &[u8],
        sent: &[u8],
        header: Header,
        request: Request,
    ) -> Option<Reply> {
        let is_copy_of_request = received == sent;
        if is_copy_of_request && self.echo == EchoState::Present {
            return None; // echo đã biết: bỏ
        }
        match decode_reply(received) {
            Ok(reply) => {
                if !matches_request(&reply, header, request) {
                    return None; // phản hồi lạc: của lệnh khác, bộ số khác hay lần gửi khác
                }
                Some(reply)
            }
            Err(FrameError::BadDataLength { .. }) if is_copy_of_request => {
                // Khung giống hệt khung gửi mà không hợp lệ làm phản hồi (vd 0x06 chỉ có 9 byte Data) thì chắc chắn là echo.
                self.echo = EchoState::Present;
                None
            }
            Err(_) => None, // khung hỏng (CRC, độ dài...): bỏ, chờ khung kế tiếp hoặc hết giờ
        }
    }
}

/// Đổi lệnh của port sang lệnh của codec.
fn to_request(command: DriverCommand) -> PortResult<Request> {
    Ok(match command {
        DriverCommand::RemoteOn => Request::SetRemoteControl(RemoteControl::On),
        DriverCommand::RemoteOff => Request::SetRemoteControl(RemoteControl::Off),
        DriverCommand::AllowOn => Request::SetPumpPermission(PumpPermission::Allow),
        DriverCommand::AllowOff => Request::SetPumpPermission(PumpPermission::Deny),
        DriverCommand::SetLimit(Ml(ml)) => {
            Request::SetVolumeMl(u32::try_from(ml).map_err(|_| {
                PortError::invalid_data(format!(
                    "lượng cài đặt {ml} ml vượt giới hạn của bộ số (u32)"
                ))
            })?)
        }
        // Đọc trạng thái dùng lệnh mở rộng 0x06: có đủ lượng đã bơm và số thứ tự lần bơm.
        DriverCommand::ReadStatus => Request::ReadExtendedStatus,
    })
}

/// Phản hồi này có đúng là của `request` (cùng serial, epoch và loại lệnh) không.
fn matches_request(reply: &Reply, header: Header, request: Request) -> bool {
    let same_header = |other: Header| other == header;
    match (reply, request) {
        (
            Reply::Ack {
                command, header: h, ..
            },
            _,
        ) => same_header(*h) && Some(*command) == expected_ack(request),
        (Reply::Status(status), Request::ReadStatus) => same_header(status.header),
        (Reply::ExtendedStatus(status), Request::ReadExtendedStatus) => same_header(status.header),
        (Reply::Status(_), _) | (Reply::ExtendedStatus(_), _) => false,
    }
}

/// Loại ACK mà một lệnh gửi đi mong đợi.
const fn expected_ack(request: Request) -> Option<AckCommand> {
    match request {
        Request::SetRemoteControl(_) => Some(AckCommand::RemoteControl),
        Request::SetPumpPermission(_) => Some(AckCommand::PumpPermission),
        Request::SetVolumeMl(_) => Some(AckCommand::SetVolume),
        Request::PrintReceipt => Some(AckCommand::PrintReceipt),
        // Lệnh đọc trả về trạng thái, không có ACK.
        Request::ReadStatus | Request::ReadExtendedStatus => None,
    }
}

const fn driver_state(state: PumpState) -> DriverState {
    match state {
        PumpState::Starting => DriverState::Starting,
        PumpState::Waiting => DriverState::Waiting,
        PumpState::Pumping => DriverState::Pumping,
        PumpState::Finished => DriverState::Finished,
    }
}

impl<T: Transport> PumpDriver for MontechPumpDriver<T> {
    fn send(&mut self, command: DriverCommand) -> PortResult<DriverReply> {
        let request = to_request(command)?;
        let is_read = matches!(command, DriverCommand::ReadStatus);

        if !is_read {
            // Lệnh điều khiển: phải biết bộ chuyển có echo hay không trước khi tin vào một ACK.
            self.probe_echo()?;
            if self.echo == EchoState::Present && is_ambiguous_under_echo(request) {
                return Err(PortError::unavailable(
                    "phát hiện echo USB-RS485: không phân biệt được phản hồi thật với echo của lệnh này, từ chối điều khiển",
                ));
            }
        }

        match self.exchange(request)? {
            Reply::Ack {
                outcome: AckOutcome::Success,
                ..
            } => Ok(DriverReply::Ack(command)),
            Reply::Ack {
                outcome: AckOutcome::Failed { code },
                ..
            } => Err(PortError::rejected(format!(
                "bộ số từ chối lệnh {command:?} (mã status {code:#04X})"
            ))),
            Reply::ExtendedStatus(status) => Ok(DriverReply::Status {
                state: driver_state(status.state),
                dispensed: Ml(u64::from(status.pumped_ml)),
                sale_seq: status.sale_seq,
            }),
            Reply::Status(status) => Ok(DriverReply::Status {
                state: driver_state(status.state),
                dispensed: Ml(u64::from(status.pumped_ml)),
                sale_seq: status.sale_seq,
            }),
        }
    }
}
