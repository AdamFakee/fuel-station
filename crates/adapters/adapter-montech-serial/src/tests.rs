//! Unit test của `adapter-montech-serial`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.
//!
//! Bộ số giả: [`FakeTransport`] nhận khung ta gửi, rồi trả về các "lần đọc" do test dựng bằng tay (kể cả echo, rác, phản hồi lạc).
//! Một lần đọc rỗng nghĩa là hết thời gian chờ.

use std::collections::VecDeque;
use std::sync::Arc;

use montech_codec::crc;
use station_core::{DurationMs, ErrorKind, Ml, PortResult, TimeMs};
use station_ports::clock::Clock;
use station_ports::pump_driver::{DriverCommand, DriverReply, DriverState, PumpDriver};

use super::*;
use crate::echo::FrameScanner;

const SERIAL: u32 = 1234;
/// 1_794_977_647 giây (ví dụ khung thật ở docs/02 mục 7.1).
const NOW_MS: u64 = 1_794_977_647_000;
const EPOCH: u32 = 1_794_977_647;

// ---- bản giả -------------------------------------------------------------------------------------

type Responder = Box<dyn FnMut(&[u8]) -> Vec<Vec<u8>> + Send>;

/// Cổng serial giả. `respond` nhận khung vừa gửi và trả về các lần đọc sẽ nhận được sau đó.
struct FakeTransport {
    respond: Responder,
    inbox: VecDeque<Vec<u8>>,
    written: Arc<std::sync::Mutex<Vec<Vec<u8>>>>,
}

impl Transport for FakeTransport {
    fn write_all(&mut self, bytes: &[u8]) -> PortResult<()> {
        self.written.lock().unwrap().push(bytes.to_vec());
        let reads = (self.respond)(bytes);
        self.inbox.extend(reads);
        Ok(())
    }

    fn read(&mut self, _timeout: DurationMs) -> PortResult<Vec<u8>> {
        Ok(self.inbox.pop_front().unwrap_or_default())
    }

    fn discard_input(&mut self) -> PortResult<()> {
        self.inbox.clear();
        Ok(())
    }
}

struct FixedClock(TimeMs);

impl Clock for FixedClock {
    fn now(&self) -> TimeMs {
        self.0
    }
}

type Written = Arc<std::sync::Mutex<Vec<Vec<u8>>>>;

fn driver_with(
    respond: impl FnMut(&[u8]) -> Vec<Vec<u8>> + Send + 'static,
) -> (MontechPumpDriver<FakeTransport>, Written) {
    let written: Written = Arc::default();
    let transport = FakeTransport {
        respond: Box::new(respond),
        inbox: VecDeque::new(),
        written: Arc::clone(&written),
    };
    let driver = MontechPumpDriver::new(transport, SERIAL, Arc::new(FixedClock(TimeMs(NOW_MS))));
    (driver, written)
}

// ---- dựng khung phản hồi bằng tay ----------------------------------------------------------------

/// `7E | Length | Cmd | Data | CRC | 7F`.
fn frame(command: u8, data: &[u8]) -> Vec<u8> {
    let mut body = vec![u8::try_from(data.len() + 2).unwrap(), command];
    body.extend_from_slice(data);
    let checksum = crc(&body);
    let mut out = vec![0x7E];
    out.extend(body);
    out.push(checksum);
    out.push(0x7F);
    out
}

fn header_bytes(serial: u32, epoch: u32) -> Vec<u8> {
    let mut out = serial.to_le_bytes().to_vec();
    out.extend(epoch.to_le_bytes());
    out
}

fn ack(command: u8, serial: u32, epoch: u32, status: u8) -> Vec<u8> {
    let mut data = header_bytes(serial, epoch);
    data.push(status);
    frame(command, &data)
}

/// Phản hồi 0x06 (37 byte Data): chỉ điền lượng đã bơm, số thứ tự lần bơm và trạng thái.
fn extended_status(serial: u32, epoch: u32, pumped_ml: u32, sale_seq: u32, state: u8) -> Vec<u8> {
    let mut data = header_bytes(serial, epoch);
    for field in [0u32, pumped_ml, 0, 0, 0, 0, sale_seq] {
        data.extend(field.to_le_bytes());
    }
    data.push(state);
    frame(0x06, &data)
}

/// Epoch trong khung ta gửi (byte 7 đến 10).
fn epoch_of(request: &[u8]) -> u32 {
    u32::from_le_bytes(request[7..11].try_into().unwrap())
}

/// Bộ số bình thường, không echo: ACK thành công mọi lệnh điều khiển, trả trạng thái cho lệnh đọc.
fn healthy_pump(request: &[u8]) -> Vec<Vec<u8>> {
    let epoch = epoch_of(request);
    match request[2] {
        0x06 => vec![extended_status(SERIAL, epoch, 915, 32, 3)],
        command => vec![ack(command, SERIAL, epoch, 0)],
    }
}

/// Bộ chuyển có echo: nghe lại khung ta gửi, rồi mới tới phản hồi thật.
fn echoing_pump(request: &[u8]) -> Vec<Vec<u8>> {
    let mut reads = vec![request.to_vec()];
    reads.extend(healthy_pump(request));
    reads
}

// ---- echo -----------------------------------------------------------------------------------------

/// khung echo giống hệt khung gửi thì bỏ
#[test]
fn strips_echo_of_own_request_before_decoding() {
    let (mut driver, _) = driver_with(echoing_pump);

    // Dò echo bằng lệnh đọc: nhận về đúng khung mình gửi (9 byte Data, không hợp lệ làm phản hồi 0x06) rồi mới tới phản hồi thật.
    assert!(driver.probe_echo().expect("không lỗi"));
    // Lệnh điều khiển: echo bị bỏ, ACK thật được nhận.
    let reply = driver.send(DriverCommand::AllowOff).expect("không lỗi");

    assert_eq!(reply, DriverReply::Ack(DriverCommand::AllowOff));
}

/// có echo thì lệnh mà phản hồi thật cũng giống hệt khung gửi (cho phép, tắt từ xa) bị từ chối, vì không phân biệt được
#[test]
fn commands_whose_real_ack_equals_the_request_are_refused_when_echo_is_present() {
    let (mut driver, _) = driver_with(echoing_pump);

    let allow = driver
        .send(DriverCommand::AllowOn)
        .expect_err("không phân biệt được");
    let remote_off = driver
        .send(DriverCommand::RemoteOff)
        .expect_err("không phân biệt được");
    let remote_on = driver
        .send(DriverCommand::RemoteOn)
        .expect("phân biệt được: ACK khác khung gửi");

    assert_eq!(allow.kind(), ErrorKind::Unavailable);
    assert_eq!(remote_off.kind(), ErrorKind::Unavailable);
    assert_eq!(remote_on, DriverReply::Ack(DriverCommand::RemoteOn));
}

/// không echo thì ACK của `AllowOn` (giống hệt khung gửi) là ACK thật
#[test]
fn identical_ack_is_accepted_when_there_is_no_echo() {
    let (mut driver, _) = driver_with(healthy_pump);

    let reply = driver.send(DriverCommand::AllowOn).expect("không lỗi");

    assert_eq!(reply, DriverReply::Ack(DriverCommand::AllowOn));
}

/// chỉ dò echo một lần (lệnh điều khiển đầu tiên), không dò lại ở các lệnh sau
#[test]
fn echo_is_probed_once_before_the_first_control_command() {
    let (mut driver, written) = driver_with(healthy_pump);

    driver.send(DriverCommand::RemoteOn).expect("không lỗi");
    driver.send(DriverCommand::AllowOn).expect("không lỗi");

    let commands: Vec<u8> = written.lock().unwrap().iter().map(|f| f[2]).collect();
    assert_eq!(
        commands,
        vec![0x06, 0x01, 0x02],
        "một lệnh dò rồi hai lệnh điều khiển"
    );
}

// ---- phản hồi lạc ---------------------------------------------------------------------------------

/// phản hồi lạc thì bỏ qua: khác serial, khác epoch, khác loại lệnh; chỉ nhận phản hồi khớp
#[test]
fn ignores_replies_with_other_serial_command_or_epoch() {
    let (mut driver, _) = driver_with(|request| {
        let epoch = epoch_of(request);
        match request[2] {
            0x06 => vec![extended_status(SERIAL, epoch, 0, 1, 1)],
            _ => vec![
                ack(0x01, 9999, epoch, 0),       // serial khác
                ack(0x01, SERIAL, epoch + 1, 0), // epoch khác (phản hồi muộn của lệnh trước)
                ack(0x03, SERIAL, epoch, 0),     // lệnh khác
                ack(0x01, SERIAL, epoch, 0),     // khớp
            ],
        }
    });

    let reply = driver.send(DriverCommand::RemoteOn).expect("không lỗi");

    assert_eq!(reply, DriverReply::Ack(DriverCommand::RemoteOn));
}

/// khung hỏng (sai CRC) bị bỏ, khung hợp lệ phía sau vẫn được nhận
#[test]
fn a_corrupted_frame_is_skipped_and_the_next_valid_one_is_used() {
    let (mut driver, _) = driver_with(|request| {
        let epoch = epoch_of(request);
        match request[2] {
            0x06 => {
                let mut bad = extended_status(SERIAL, epoch, 0, 1, 1);
                let crc_position = bad.len() - 2;
                bad[crc_position] ^= 0xFF; // hỏng CRC
                vec![bad, extended_status(SERIAL, epoch, 500, 7, 2)]
            }
            command => vec![ack(command, SERIAL, epoch, 0)],
        }
    });

    let reply = driver.send(DriverCommand::ReadStatus).expect("không lỗi");

    assert_eq!(
        reply,
        DriverReply::Status {
            state: DriverState::Pumping,
            dispensed: Ml(500),
            sale_seq: 7
        }
    );
}

/// phản hồi bị cắt làm nhiều lần đọc vẫn ghép lại được
#[test]
fn a_reply_split_across_several_reads_is_reassembled() {
    let (mut driver, _) = driver_with(|request| {
        let epoch = epoch_of(request);
        let whole = extended_status(SERIAL, epoch, 25_825, 45, 3);
        vec![
            whole[..10].to_vec(),
            whole[10..25].to_vec(),
            whole[25..].to_vec(),
        ]
    });

    let reply = driver.send(DriverCommand::ReadStatus).expect("không lỗi");

    assert_eq!(
        reply,
        DriverReply::Status {
            state: DriverState::Finished,
            dispensed: Ml(25_825),
            sale_seq: 45
        }
    );
}

// ---- lỗi ------------------------------------------------------------------------------------------

/// không có phản hồi hợp lệ thì `Timeout` (thử lại được; adapter không tự thử lại)
#[test]
fn returns_timeout_error_when_no_valid_reply() {
    let (mut driver, written) = driver_with(|_| Vec::new());

    let error = driver.send(DriverCommand::ReadStatus).expect_err("im lặng");

    assert_eq!(error.kind(), ErrorKind::Timeout);
    assert!(error.is_retryable());
    assert_eq!(written.lock().unwrap().len(), 1, "không tự gửi lại");
}

/// toàn phản hồi lạc rồi im lặng cũng là `Timeout`
#[test]
fn only_stray_replies_then_silence_is_a_timeout() {
    let (mut driver, _) = driver_with(|request| {
        let epoch = epoch_of(request);
        vec![extended_status(4321, epoch, 0, 1, 1)] // bộ số khác
    });

    let error = driver
        .send(DriverCommand::ReadStatus)
        .expect_err("không có phản hồi khớp");

    assert_eq!(error.kind(), ErrorKind::Timeout);
}

/// status khác 0 thì `Rejected` (không thử lại cũng vô ích)
#[test]
fn maps_nonzero_ack_status_to_rejected() {
    let (mut driver, _) = driver_with(|request| {
        let epoch = epoch_of(request);
        match request[2] {
            0x06 => vec![extended_status(SERIAL, epoch, 0, 1, 1)],
            command => vec![ack(command, SERIAL, epoch, 0x03)],
        }
    });

    let error = driver
        .send(DriverCommand::SetLimit(Ml(150_000)))
        .expect_err("bị từ chối");

    assert_eq!(error.kind(), ErrorKind::Rejected);
    assert!(!error.is_retryable());
    assert!(
        error.message().contains("0x03"),
        "thông báo: {}",
        error.message()
    );
}

/// lượng cài đặt vượt `u32` thì từ chối từ phía ta, không gửi gì
#[test]
fn a_limit_too_large_for_the_device_is_invalid_data_and_sends_nothing() {
    let (mut driver, written) = driver_with(healthy_pump);

    let error = driver
        .send(DriverCommand::SetLimit(Ml(u64::MAX)))
        .expect_err("quá lớn");

    assert_eq!(error.kind(), ErrorKind::InvalidData);
    assert!(written.lock().unwrap().is_empty());
}

// ---- ánh xạ ----------------------------------------------------------------------------------------

/// đọc trạng thái dùng lệnh 0x06 và trả lượng đã bơm, số thứ tự lần bơm, trạng thái
#[test]
fn read_status_uses_the_extended_command_and_maps_all_fields() {
    let (mut driver, written) = driver_with(healthy_pump);

    let reply = driver.send(DriverCommand::ReadStatus).expect("không lỗi");

    assert_eq!(
        reply,
        DriverReply::Status {
            state: DriverState::Finished,
            dispensed: Ml(915),
            sale_seq: 32
        }
    );
    assert_eq!(written.lock().unwrap()[0][2], 0x06);
}

/// các lệnh điều khiển gửi đúng mã lệnh và giá trị (0x02: cho phép là 0x00, ngược với 0x01)
#[test]
fn control_commands_send_the_right_command_codes_and_values() {
    let (mut driver, written) = driver_with(healthy_pump);

    for command in [
        DriverCommand::RemoteOn,
        DriverCommand::AllowOn,
        DriverCommand::SetLimit(Ml(150_000)),
        DriverCommand::AllowOff,
        DriverCommand::RemoteOff,
    ] {
        driver.send(command).expect("không lỗi");
    }

    // Bỏ khung dò echo đầu tiên; lấy (mã lệnh, byte Data đầu tiên sau serial và epoch).
    let sent: Vec<(u8, u8)> = written
        .lock()
        .unwrap()
        .iter()
        .skip(1)
        .map(|f| (f[2], f[11]))
        .collect();
    assert_eq!(
        sent,
        vec![
            (0x01, 0x01), // bật điều khiển từ xa
            (0x02, 0x00), // cho phép: 0x00
            (0x03, 0xF0), // 150 000 ml = 0x000249F0, byte thấp trước
            (0x02, 0x01), // không cho: 0x01
            (0x01, 0x00), // tắt điều khiển từ xa
        ]
    );
}

/// epoch gửi kèm là giây Unix lấy từ `Clock`
#[test]
fn epoch_is_unix_seconds_taken_from_the_clock() {
    let (mut driver, written) = driver_with(healthy_pump);

    driver.send(DriverCommand::ReadStatus).expect("không lỗi");

    assert_eq!(epoch_of(&written.lock().unwrap()[0]), EPOCH);
}

// ---- tách khung -------------------------------------------------------------------------------------

/// rác đứng trước khung, hai khung dính nhau, và byte 0x7E giả (không đủ khung) đều được xử lý
#[test]
fn scanner_skips_garbage_splits_back_to_back_frames_and_resyncs() {
    let first = ack(0x01, SERIAL, EPOCH, 0);
    let second = ack(0x02, SERIAL, EPOCH, 0);
    let mut scanner = FrameScanner::default();

    // rác, một 0x7E lẻ với độ dài sai, rồi hai khung dính nhau
    let mut stream = vec![0x00, 0xFF, 0x7E, 0x02, 0x11, 0x22];
    stream.extend(&first);
    stream.extend(&second);
    scanner.push(&stream);

    assert_eq!(scanner.next_frame(), Some(first));
    assert_eq!(scanner.next_frame(), Some(second));
    assert_eq!(scanner.next_frame(), None);
}

/// khung chưa đủ thì chờ, đủ thì trả
#[test]
fn scanner_waits_for_the_rest_of_a_partial_frame() {
    let whole = ack(0x03, SERIAL, EPOCH, 0);
    let mut scanner = FrameScanner::default();

    scanner.push(&whole[..6]);
    assert_eq!(scanner.next_frame(), None);
    scanner.push(&whole[6..]);

    assert_eq!(scanner.next_frame(), Some(whole));
}

// ---- thiết bị thật ----------------------------------------------------------------------------------

/// cần thiết bị thật
#[test]
#[ignore = "hardware"]
fn hardware_read_status_returns_online_pump() {
    panic!("cần bộ số thật nối cổng COM: chạy bằng `cargo test -- --ignored` khi có thiết bị");
}
