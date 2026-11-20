//! `montech-codec`: Đổi qua lại giữa byte và lệnh/phản hồi Montech RS-485. Thuần, không I/O.
//!
//! # Input
//! - `&[u8]`: khung thô nhận từ đường truyền ([`decode_reply`]).
//! - [`Header`] (serial trụ + epoch, do người gọi cung cấp) và [`Request`] ([`encode_request`]).
//!
//! # Output
//! - `Vec<u8>`: khung `0x7E | Length | Cmd | Data | CRC | 0x7F`.
//! - [`Reply`] đã giải mã (ACK, trạng thái, trạng thái mở rộng) hoặc [`FrameError`].
//!
//! # Không làm
//! - Mở cổng serial, đọc đồng hồ (epoch là tham số).
//! - Biết "khi nào nên mở khóa".
//! - Phụ thuộc `station-core` (đây là lớp dây, độc lập).
//!
//! # Khung
//! - `Length` = số byte từ `Cmd` đến `CRC` (tức `Data` + 2); cả khung dài `Length + 3` byte.
//! - `CRC` = XOR các byte từ `Length` đến byte cuối của `Data`.
//! - Số nhiều byte là little-endian.
//!
//! Chi tiết ở `README.md` cùng thư mục và `docs/02-montech-protocol.md`.

#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]
// FSM: match phải liệt kê hết các trạng thái và sự kiện, không dùng `_ =>`, để thêm biến thể mới thì trình biên dịch báo chỗ cần sửa.
#![warn(
    clippy::wildcard_enum_match_arm,
    clippy::match_wildcard_for_single_variants
)]

use thiserror::Error;

const START_MARKER: u8 = 0x7E;
const END_MARKER: u8 = 0x7F;

/// Số byte nhỏ nhất của một khung hợp lệ: `7E | Length | Cmd | CRC | 7F` (không có Data).
const MIN_FRAME_LEN: usize = 5;
/// Phần cộng thêm vào `Length` để ra độ dài cả khung (`7E`, `Length`, `7F`).
const FRAME_OVERHEAD: usize = 3;
/// `Length` tính cả `Cmd` và `CRC`: Data dài bằng `Length - 2`.
const CMD_AND_CRC_LEN: usize = 2;

const CMD_REMOTE_CONTROL: u8 = 0x01;
const CMD_PUMP_PERMISSION: u8 = 0x02;
const CMD_SET_VOLUME: u8 = 0x03;
const CMD_READ_STATUS: u8 = 0x04;
const CMD_PRINT_RECEIPT: u8 = 0x05;
const CMD_READ_EXTENDED_STATUS: u8 = 0x06;

/// Độ dài Data của ACK: `serial(4) + epoch(4) + status(1)`.
const ACK_DATA_LEN: usize = 9;
/// Độ dài Data của phản hồi lệnh `0x04`.
const STATUS_DATA_LEN: usize = 21;
/// Độ dài Data của phản hồi lệnh `0x06`.
const EXTENDED_STATUS_DATA_LEN: usize = 37;

/// Phần đầu Data có trong MỌI lệnh và phản hồi: trụ nào, và đồng hồ của máy tính lúc gửi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// Serial của bộ số trụ (số 4 byte, vd 1234).
    pub serial: u32,
    /// Thời điểm gửi, tính bằng giây từ 1970 (epoch). Người gọi cung cấp, crate không đọc đồng hồ.
    pub epoch: u32,
}

/// Bật/tắt chế độ điều khiển từ xa (lệnh `0x01`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteControl {
    /// Khóa bàn phím trụ, chỉ máy tính điều khiển (byte `0x01`).
    On,
    /// Trả trụ về chạy thủ công (byte `0x00`).
    Off,
}

/// Cho phép hay không cho phép bơm (lệnh `0x02`).
///
/// Chú ý: byte trên đường truyền **ngược** với `RemoteControl`: cho phép là `0x00`, không cho là `0x01`.
/// Kiểu này tồn tại để người gọi không phải nhớ chuyện đó.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PumpPermission {
    /// Cho phép bơm (byte `0x00`).
    Allow,
    /// Không cho bơm, đóng van và kết thúc lần bơm (byte `0x01`).
    Deny,
}

/// Lệnh gửi xuống trụ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// `0x01`: bật/tắt điều khiển từ xa.
    SetRemoteControl(RemoteControl),
    /// `0x02`: cho phép hay chặn bơm. Chỉ có tác dụng khi điều khiển từ xa đang bật.
    SetPumpPermission(PumpPermission),
    /// `0x03`: đặt số lượng cần bơm, đơn vị mililít (150 lít là 150000).
    SetVolumeMl(u32),
    /// `0x04`: đọc trạng thái (ngắn).
    ReadStatus,
    /// `0x05`: in hóa đơn lần bơm hiện tại.
    PrintReceipt,
    /// `0x06`: đọc trạng thái mở rộng (thêm tiền, đơn giá, tổng tích lũy).
    ReadExtendedStatus,
}

/// Trạng thái của trụ (byte cuối của phản hồi `0x04` và `0x06`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PumpState {
    /// `0x00`: đang khởi động.
    Starting,
    /// `0x01`: chờ.
    Waiting,
    /// `0x02`: đang bơm.
    Pumping,
    /// `0x03`: kết thúc lần bơm.
    Finished,
}

/// Lệnh mà một ACK trả lời.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AckCommand {
    /// Trả lời lệnh `0x01`.
    RemoteControl,
    /// Trả lời lệnh `0x02`.
    PumpPermission,
    /// Trả lời lệnh `0x03`.
    SetVolume,
    /// Trả lời lệnh `0x05`.
    PrintReceipt,
}

/// Kết quả trong ACK.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AckOutcome {
    /// Status `0x00`: trụ đã thực hiện.
    Success,
    /// Status khác `0x00`: trụ từ chối. Mang theo mã gốc (vd `0x01` cho lệnh 01, `0x03` cho lệnh 03).
    Failed {
        /// Mã status thô trụ trả về.
        code: u8,
    },
}

/// Phản hồi đã giải mã.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    /// Xác nhận một lệnh `0x01`, `0x02`, `0x03` hoặc `0x05`.
    ///
    /// Cẩn thận: ACK thành công của `0x02 Allow` giống HỆT khung gửi đi. Trên cáp USB-RS485 có "echo" thì khung gửi
    /// của chính mình đọc lại cũng trông như ACK: người gọi phải tự chống nhầm (xem `docs/02-montech-protocol.md`).
    Ack {
        /// Lệnh được trả lời.
        command: AckCommand,
        /// Serial và epoch trụ lặp lại.
        header: Header,
        /// Thành công hay thất bại.
        outcome: AckOutcome,
    },
    /// Phản hồi lệnh `0x04`.
    Status(Status),
    /// Phản hồi lệnh `0x06`.
    ExtendedStatus(ExtendedStatus),
}

/// Trạng thái ngắn (lệnh `0x04`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    /// Serial và epoch.
    pub header: Header,
    /// Lượng cài đặt, mililít.
    pub set_ml: u32,
    /// Lượng đã bơm, mililít.
    pub pumped_ml: u32,
    /// Số thứ tự lần bơm.
    pub sale_seq: u32,
    /// Trạng thái trụ.
    pub state: PumpState,
}

/// Trạng thái mở rộng (lệnh `0x06`, 37 byte Data).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtendedStatus {
    /// Serial và epoch.
    pub header: Header,
    /// Lượng cài đặt, mililít.
    pub set_ml: u32,
    /// Lượng đã bơm, mililít.
    pub pumped_ml: u32,
    /// Số tiền của lần bơm này (đồng).
    pub cost: u32,
    /// Đơn giá, đồng trên mỗi lít.
    pub price_per_liter: u32,
    /// Tổng lượng tích lũy của bộ số, mililít.
    pub total_ml: u32,
    /// Tổng tiền tích lũy của bộ số (đồng).
    pub total_cash: u32,
    /// Số thứ tự lần bơm.
    pub sale_seq: u32,
    /// Trạng thái trụ.
    pub state: PumpState,
}

/// Lý do một chuỗi byte không phải khung hợp lệ.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FrameError {
    /// Ngắn hơn khung nhỏ nhất.
    #[error("khung quá ngắn: {len} byte, tối thiểu 5")]
    TooShort {
        /// Số byte nhận được.
        len: usize,
    },
    /// Byte đầu không phải `0x7E`.
    #[error("thiếu 0x7E ở đầu khung, gặp {found:#04X}")]
    MissingStartMarker {
        /// Byte đầu thực tế.
        found: u8,
    },
    /// Byte cuối không phải `0x7F`.
    #[error("thiếu 0x7F ở cuối khung, gặp {found:#04X}")]
    MissingEndMarker {
        /// Byte cuối thực tế.
        found: u8,
    },
    /// `Length` khai báo không khớp số byte thực.
    #[error("Length lệch: khung phải dài {expected} byte, thực tế {actual}")]
    LengthMismatch {
        /// Độ dài cả khung theo `Length`.
        expected: usize,
        /// Độ dài thực tế.
        actual: usize,
    },
    /// CRC sai.
    #[error("CRC sai: tính ra {expected:#04X}, khung ghi {found:#04X}")]
    BadCrc {
        /// CRC tính từ nội dung.
        expected: u8,
        /// CRC ghi trong khung.
        found: u8,
    },
    /// Mã lệnh không biết (không phải 0x01 đến 0x06).
    #[error("mã lệnh không biết: {code:#04X}")]
    UnknownCommand {
        /// Mã lệnh nhận được.
        code: u8,
    },
    /// Data không đúng độ dài của lệnh này.
    #[error("lệnh {command:#04X} cần {expected} byte Data, nhận {actual}")]
    BadDataLength {
        /// Mã lệnh.
        command: u8,
        /// Độ dài Data đúng.
        expected: usize,
        /// Độ dài Data thực tế.
        actual: usize,
    },
    /// Byte trạng thái trụ không phải 0x00 đến 0x03.
    #[error("trạng thái trụ không biết: {code:#04X}")]
    UnknownPumpState {
        /// Byte trạng thái nhận được.
        code: u8,
    },
}

/// CRC của khung: XOR các byte từ `Length` đến byte cuối của `Data`.
///
/// Truyền vào đúng đoạn đó (không gồm `0x7E`, CRC, `0x7F`).
#[must_use]
pub fn crc(length_to_data: &[u8]) -> u8 {
    length_to_data.iter().fold(0, |acc, byte| acc ^ byte)
}

/// Dựng khung gửi xuống trụ.
#[must_use]
pub fn encode_request(header: Header, request: Request) -> Vec<u8> {
    let mut data = Vec::with_capacity(ACK_DATA_LEN + 4);
    data.extend_from_slice(&header.serial.to_le_bytes());
    data.extend_from_slice(&header.epoch.to_le_bytes());
    match request {
        Request::SetRemoteControl(RemoteControl::On) => data.push(0x01),
        Request::SetRemoteControl(RemoteControl::Off) => data.push(0x00),
        // Ngược với RemoteControl: 0x00 là cho phép.
        Request::SetPumpPermission(PumpPermission::Allow) => data.push(0x00),
        Request::SetPumpPermission(PumpPermission::Deny) => data.push(0x01),
        Request::SetVolumeMl(ml) => data.extend_from_slice(&ml.to_le_bytes()),
        Request::ReadStatus | Request::PrintReceipt | Request::ReadExtendedStatus => {
            data.push(0x00);
        }
    }
    build_frame(command_code(request), &data)
}

fn command_code(request: Request) -> u8 {
    match request {
        Request::SetRemoteControl(_) => CMD_REMOTE_CONTROL,
        Request::SetPumpPermission(_) => CMD_PUMP_PERMISSION,
        Request::SetVolumeMl(_) => CMD_SET_VOLUME,
        Request::ReadStatus => CMD_READ_STATUS,
        Request::PrintReceipt => CMD_PRINT_RECEIPT,
        Request::ReadExtendedStatus => CMD_READ_EXTENDED_STATUS,
    }
}

/// Ghép `7E | Length | Cmd | Data | CRC | 7F`.
fn build_frame(command: u8, data: &[u8]) -> Vec<u8> {
    // Data của mọi lệnh gửi đi tối đa 13 byte nên không bao giờ vượt 255; `MAX` chỉ để thoả kiểu, không bao giờ xảy ra.
    let length = u8::try_from(data.len() + CMD_AND_CRC_LEN).unwrap_or(u8::MAX);

    let mut frame = Vec::with_capacity(data.len() + MIN_FRAME_LEN);
    frame.push(START_MARKER);
    frame.push(length);
    frame.push(command);
    frame.extend_from_slice(data);
    let checksum = frame.get(1..).map_or(0, crc);
    frame.push(checksum);
    frame.push(END_MARKER);
    frame
}

/// Giải mã khung nhận từ trụ.
///
/// # Errors
/// [`FrameError`] nếu khung sai cấu trúc, sai CRC, mã lệnh lạ, độ dài Data không đúng, hoặc trạng thái trụ lạ.
pub fn decode_reply(bytes: &[u8]) -> Result<Reply, FrameError> {
    let (command, data) = split_frame(bytes)?;
    match command {
        CMD_REMOTE_CONTROL => decode_ack(AckCommand::RemoteControl, command, data),
        CMD_PUMP_PERMISSION => decode_ack(AckCommand::PumpPermission, command, data),
        CMD_SET_VOLUME => decode_ack(AckCommand::SetVolume, command, data),
        CMD_PRINT_RECEIPT => decode_ack(AckCommand::PrintReceipt, command, data),
        CMD_READ_STATUS => decode_status(command, data).map(Reply::Status),
        CMD_READ_EXTENDED_STATUS => {
            decode_extended_status(command, data).map(Reply::ExtendedStatus)
        }
        _ => Err(FrameError::UnknownCommand { code: command }),
    }
}

/// Kiểm tra cấu trúc, độ dài, CRC; trả về mã lệnh và Data.
fn split_frame(bytes: &[u8]) -> Result<(u8, &[u8]), FrameError> {
    if bytes.len() < MIN_FRAME_LEN {
        return Err(FrameError::TooShort { len: bytes.len() });
    }
    let first = bytes.first().copied().unwrap_or_default();
    if first != START_MARKER {
        return Err(FrameError::MissingStartMarker { found: first });
    }
    let last = bytes.last().copied().unwrap_or_default();
    if last != END_MARKER {
        return Err(FrameError::MissingEndMarker { found: last });
    }
    let length = bytes.get(1).copied().unwrap_or_default();
    let expected_len = usize::from(length) + FRAME_OVERHEAD;
    if expected_len != bytes.len() {
        return Err(FrameError::LengthMismatch {
            expected: expected_len,
            actual: bytes.len(),
        });
    }

    // Từ Length đến hết Data, rồi CRC, rồi 0x7F.
    let body_end = bytes.len() - 2;
    let body = bytes.get(1..body_end).unwrap_or_default();
    let found_crc = bytes.get(body_end).copied().unwrap_or_default();
    let expected_crc = crc(body);
    if expected_crc != found_crc {
        return Err(FrameError::BadCrc {
            expected: expected_crc,
            found: found_crc,
        });
    }

    let command = bytes.get(2).copied().unwrap_or_default();
    let data = bytes.get(3..body_end).unwrap_or_default();
    Ok((command, data))
}

fn decode_ack(kind: AckCommand, command: u8, data: &[u8]) -> Result<Reply, FrameError> {
    let mut fields = Fields::new(command, data, ACK_DATA_LEN)?;
    let header = fields.header()?;
    let status = fields.byte()?;
    let outcome = match status {
        0x00 => AckOutcome::Success,
        code => AckOutcome::Failed { code },
    };
    Ok(Reply::Ack {
        command: kind,
        header,
        outcome,
    })
}

fn decode_status(command: u8, data: &[u8]) -> Result<Status, FrameError> {
    let mut fields = Fields::new(command, data, STATUS_DATA_LEN)?;
    Ok(Status {
        header: fields.header()?,
        set_ml: fields.u32()?,
        pumped_ml: fields.u32()?,
        sale_seq: fields.u32()?,
        state: pump_state(fields.byte()?)?,
    })
}

fn decode_extended_status(command: u8, data: &[u8]) -> Result<ExtendedStatus, FrameError> {
    let mut fields = Fields::new(command, data, EXTENDED_STATUS_DATA_LEN)?;
    Ok(ExtendedStatus {
        header: fields.header()?,
        set_ml: fields.u32()?,
        pumped_ml: fields.u32()?,
        cost: fields.u32()?,
        price_per_liter: fields.u32()?,
        total_ml: fields.u32()?,
        total_cash: fields.u32()?,
        sale_seq: fields.u32()?,
        state: pump_state(fields.byte()?)?,
    })
}

fn pump_state(code: u8) -> Result<PumpState, FrameError> {
    match code {
        0x00 => Ok(PumpState::Starting),
        0x01 => Ok(PumpState::Waiting),
        0x02 => Ok(PumpState::Pumping),
        0x03 => Ok(PumpState::Finished),
        _ => Err(FrameError::UnknownPumpState { code }),
    }
}

/// Đọc lần lượt các trường của Data theo thứ tự. Đã kiểm tra độ dài lúc tạo nên đọc không thể thiếu byte.
struct Fields<'a> {
    command: u8,
    data: &'a [u8],
    position: usize,
}

impl<'a> Fields<'a> {
    fn new(command: u8, data: &'a [u8], expected_len: usize) -> Result<Self, FrameError> {
        if data.len() != expected_len {
            return Err(FrameError::BadDataLength {
                command,
                expected: expected_len,
                actual: data.len(),
            });
        }
        Ok(Self {
            command,
            data,
            position: 0,
        })
    }

    fn byte(&mut self) -> Result<u8, FrameError> {
        let value = self.data.get(self.position).copied();
        self.position += 1;
        value.ok_or(self.short())
    }

    fn u32(&mut self) -> Result<u32, FrameError> {
        let end = self.position + 4;
        let raw = self
            .data
            .get(self.position..end)
            .and_then(|slice| <[u8; 4]>::try_from(slice).ok());
        self.position = end;
        raw.map(u32::from_le_bytes).ok_or(self.short())
    }

    fn header(&mut self) -> Result<Header, FrameError> {
        Ok(Header {
            serial: self.u32()?,
            epoch: self.u32()?,
        })
    }

    /// Chỉ xảy ra nếu code đọc nhiều trường hơn độ dài đã khai báo (lỗi lập trình), không phải do dữ liệu.
    fn short(&self) -> FrameError {
        FrameError::BadDataLength {
            command: self.command,
            expected: self.position,
            actual: self.data.len(),
        }
    }
}

#[cfg(test)]
mod tests;
