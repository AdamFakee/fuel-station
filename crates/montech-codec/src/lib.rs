//! Bộ mã hoá / giải mã khung RS-485 của bộ số Montech (tài liệu v1.6).
//!
//! Khung: `0x7E | Length | Cmd | Data... | CRC | 0x7F`
//! - `Length` = số byte từ `Cmd` đến `CRC` (luôn >= 2)
//! - `CRC`    = XOR các byte từ `Length` đến byte cuối của `Data`
//! - Số nhiều byte (u32) là **little-endian**
//!
//! Đây là logic thuần: không đụng cổng serial, không đọc đồng hồ. Test được 100% trên máy tính.
//! Xem các điểm còn mơ hồ của tài liệu ở `docs/02-montech-protocol.md`.

pub const START: u8 = 0x7E;
pub const STOP: u8 = 0x7F;

/// serial (4) + epoch (4) đứng đầu phần Data của mọi lệnh.
const HEADER_LEN: usize = 8;
/// Độ dài Data của các khung phản hồi (đã gồm 8 byte header).
const ACK_DATA_LEN: usize = 9;
const STATUS_DATA_LEN: usize = 21;
const STATUS_EXT_DATA_LEN: usize = 37;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FrameError {
    #[error("khung quá ngắn")]
    TooShort,
    #[error("byte mở đầu sai: {0:#04X}")]
    BadStart(u8),
    #[error("byte kết thúc sai: {0:#04X}")]
    BadStop(u8),
    #[error("độ dài sai: khai báo {declared}, thực tế {actual} byte")]
    BadLength { declared: u8, actual: usize },
    #[error("CRC sai: tính ra {expected:#04X}, nhận {got:#04X}")]
    BadCrc { expected: u8, got: u8 },
    #[error("Data quá dài: {0} byte")]
    DataTooLong(usize),
    #[error("mã lệnh lạ: {0:#04X}")]
    UnknownCmd(u8),
    #[error("dữ liệu không hợp lệ: {0}")]
    BadData(&'static str),
}

/// XOR tất cả byte (cách tính CRC của Montech).
pub fn xor_crc(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |acc, b| acc ^ b)
}

// ---------------------------------------------------------------------------
// Tầng 1: khung thô (chưa hiểu ý nghĩa lệnh)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub cmd: u8,
    pub data: Vec<u8>,
}

impl Frame {
    pub fn encode(&self) -> Result<Vec<u8>, FrameError> {
        // Length = Cmd (1) + Data (n) + CRC (1)
        let length = self.data.len() + 2;
        let length_byte =
            u8::try_from(length).map_err(|_| FrameError::DataTooLong(self.data.len()))?;

        let mut out = Vec::with_capacity(length + 3);
        out.push(START);
        out.push(length_byte);
        out.push(self.cmd);
        out.extend_from_slice(&self.data);
        let crc = xor_crc(&out[1..]); // từ Length đến hết Data
        out.push(crc);
        out.push(STOP);
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Frame, FrameError> {
        // Tối thiểu: START, Length, Cmd, CRC, STOP
        if bytes.len() < 5 {
            return Err(FrameError::TooShort);
        }
        if bytes[0] != START {
            return Err(FrameError::BadStart(bytes[0]));
        }
        let declared = bytes[1];
        if declared < 2 || bytes.len() != declared as usize + 3 {
            return Err(FrameError::BadLength {
                declared,
                actual: bytes.len(),
            });
        }
        let stop = bytes[bytes.len() - 1];
        if stop != STOP {
            return Err(FrameError::BadStop(stop));
        }
        let crc_index = bytes.len() - 2;
        let expected = xor_crc(&bytes[1..crc_index]);
        let got = bytes[crc_index];
        if expected != got {
            return Err(FrameError::BadCrc { expected, got });
        }
        Ok(Frame {
            cmd: bytes[2],
            data: bytes[3..crc_index].to_vec(),
        })
    }
}

// ---------------------------------------------------------------------------
// Tầng 2: lệnh và phản hồi có kiểu
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// Mã serial của bộ số (cũng là "địa chỉ" khi nhiều trụ chung một bus).
    pub serial: u32,
    /// Epoch giây của máy tính lúc gửi.
    pub epoch: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// 0x01: `on = true` khoá bàn phím trụ, chỉ máy tính điều khiển.
    RemoteControl { on: bool },
    /// 0x02: cho phép mở van khi có người bóp cò. Chỉ có tác dụng khi RemoteControl đang ON.
    AllowPump { allow: bool },
    /// 0x03: đặt số lít tối đa, đơn vị **mililít**.
    SetLimitMl(u32),
    /// 0x04: đọc trạng thái.
    ReadStatus,
    /// 0x05: in hoá đơn lần bơm hiện tại.
    PrintBill,
    /// 0x06: đọc trạng thái mở rộng (thêm tiền, đơn giá, tổng tích luỹ).
    ReadStatusExt,
}

impl Request {
    pub fn cmd(&self) -> u8 {
        match self {
            Request::RemoteControl { .. } => 0x01,
            Request::AllowPump { .. } => 0x02,
            Request::SetLimitMl(_) => 0x03,
            Request::ReadStatus => 0x04,
            Request::PrintBill => 0x05,
            Request::ReadStatusExt => 0x06,
        }
    }

    fn payload(&self) -> Vec<u8> {
        match self {
            Request::RemoteControl { on } => vec![u8::from(*on)],
            // CẠM BẪY: lệnh 0x02 dùng giá trị NGƯỢC lệnh 0x01 (0x00 = cho phép, 0x01 = không).
            Request::AllowPump { allow } => vec![if *allow { 0x00 } else { 0x01 }],
            Request::SetLimitMl(ml) => ml.to_le_bytes().to_vec(),
            Request::ReadStatus | Request::PrintBill | Request::ReadStatusExt => vec![0x00],
        }
    }
}

pub fn encode_request(header: Header, request: &Request) -> Vec<u8> {
    let mut data = Vec::with_capacity(HEADER_LEN + 4);
    push_header(&mut data, header);
    data.extend_from_slice(&request.payload());
    Frame {
        cmd: request.cmd(),
        data,
    }
    .encode()
    .expect("lệnh luôn nhỏ hơn 255 byte")
}

pub fn decode_request(bytes: &[u8]) -> Result<(Header, Request), FrameError> {
    let frame = Frame::decode(bytes)?;
    if frame.data.len() <= HEADER_LEN {
        return Err(FrameError::BadData("thiếu payload"));
    }
    let header = read_header(&frame.data);
    let payload = &frame.data[HEADER_LEN..];
    let request = match frame.cmd {
        0x01 => Request::RemoteControl {
            on: flag(payload, 0x01, 0x00)?,
        },
        0x02 => Request::AllowPump {
            allow: flag(payload, 0x00, 0x01)?,
        },
        0x03 => {
            let raw: [u8; 4] = payload
                .try_into()
                .map_err(|_| FrameError::BadData("số lít phải đủ 4 byte"))?;
            Request::SetLimitMl(u32::from_le_bytes(raw))
        }
        0x04..=0x06 => {
            if payload != [0x00] {
                return Err(FrameError::BadData("data type phải là 0x00"));
            }
            match frame.cmd {
                0x04 => Request::ReadStatus,
                0x05 => Request::PrintBill,
                _ => Request::ReadStatusExt,
            }
        }
        other => return Err(FrameError::UnknownCmd(other)),
    };
    Ok((header, request))
}

/// Trạng thái bộ số báo về (byte status của lệnh 0x04 / 0x06).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceState {
    /// 0x00 đang khởi động
    Init,
    /// 0x01 chờ bơm
    Idle,
    /// 0x02 đang bơm
    Pumping,
    /// 0x03 kết thúc bơm
    Finished,
}

impl TryFrom<u8> for DeviceState {
    type Error = FrameError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0x00 => Ok(DeviceState::Init),
            0x01 => Ok(DeviceState::Idle),
            0x02 => Ok(DeviceState::Pumping),
            0x03 => Ok(DeviceState::Finished),
            _ => Err(FrameError::BadData("status trụ bơm lạ")),
        }
    }
}

impl From<DeviceState> for u8 {
    fn from(state: DeviceState) -> u8 {
        match state {
            DeviceState::Init => 0x00,
            DeviceState::Idle => 0x01,
            DeviceState::Pumping => 0x02,
            DeviceState::Finished => 0x03,
        }
    }
}

/// Phản hồi của lệnh 0x01, 0x02, 0x03, 0x05: `status == 0` là thành công.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ack {
    pub cmd: u8,
    pub header: Header,
    pub status: u8,
}

impl Ack {
    pub fn is_ok(&self) -> bool {
        self.status == 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusReport {
    pub header: Header,
    pub limit_ml: u32,
    pub dispensed_ml: u32,
    /// Số thứ tự lần bơm, bộ số tự tăng sau mỗi lần.
    pub seq: u32,
    pub state: DeviceState,
}

/// Lệnh 0x06. ⚠️ Thứ tự trường suy ra từ bảng trong tài liệu, cần đối chiếu với thiết bị thật.
/// Đơn vị tiền, đơn giá, tổng tích luỹ chưa được tài liệu nêu rõ nên để giá trị thô.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusExtReport {
    pub base: StatusReport,
    pub amount: u32,
    pub unit_price: u32,
    pub total_volume: u32,
    pub total_amount: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Response {
    Ack(Ack),
    Status(StatusReport),
    StatusExt(StatusExtReport),
}

pub fn decode_response(bytes: &[u8]) -> Result<Response, FrameError> {
    let frame = Frame::decode(bytes)?;
    let data = &frame.data;
    let expect_len = |len: usize| {
        if data.len() == len {
            Ok(())
        } else {
            Err(FrameError::BadData("độ dài Data không khớp với lệnh"))
        }
    };

    match frame.cmd {
        0x01 | 0x02 | 0x03 | 0x05 => {
            expect_len(ACK_DATA_LEN)?;
            Ok(Response::Ack(Ack {
                cmd: frame.cmd,
                header: read_header(data),
                status: data[8],
            }))
        }
        0x04 => {
            expect_len(STATUS_DATA_LEN)?;
            Ok(Response::Status(StatusReport {
                header: read_header(data),
                limit_ml: u32_at(data, 8),
                dispensed_ml: u32_at(data, 12),
                seq: u32_at(data, 16),
                state: DeviceState::try_from(data[20])?,
            }))
        }
        0x06 => {
            expect_len(STATUS_EXT_DATA_LEN)?;
            Ok(Response::StatusExt(StatusExtReport {
                base: StatusReport {
                    header: read_header(data),
                    limit_ml: u32_at(data, 8),
                    dispensed_ml: u32_at(data, 12),
                    seq: u32_at(data, 32),
                    state: DeviceState::try_from(data[36])?,
                },
                amount: u32_at(data, 16),
                unit_price: u32_at(data, 20),
                total_volume: u32_at(data, 24),
                total_amount: u32_at(data, 28),
            }))
        }
        other => Err(FrameError::UnknownCmd(other)),
    }
}

/// Dùng cho bộ giả lập và test.
pub fn encode_response(response: &Response) -> Vec<u8> {
    let mut data = Vec::new();
    let cmd = match response {
        Response::Ack(ack) => {
            push_header(&mut data, ack.header);
            data.push(ack.status);
            ack.cmd
        }
        Response::Status(s) => {
            push_header(&mut data, s.header);
            for v in [s.limit_ml, s.dispensed_ml, s.seq] {
                data.extend_from_slice(&v.to_le_bytes());
            }
            data.push(u8::from(s.state));
            0x04
        }
        Response::StatusExt(e) => {
            push_header(&mut data, e.base.header);
            for v in [
                e.base.limit_ml,
                e.base.dispensed_ml,
                e.amount,
                e.unit_price,
                e.total_volume,
                e.total_amount,
                e.base.seq,
            ] {
                data.extend_from_slice(&v.to_le_bytes());
            }
            data.push(u8::from(e.base.state));
            0x06
        }
    };
    Frame { cmd, data }
        .encode()
        .expect("phản hồi luôn nhỏ hơn 255 byte")
}

// ---------------------------------------------------------------------------
// Hàm phụ
// ---------------------------------------------------------------------------

fn push_header(out: &mut Vec<u8>, header: Header) {
    out.extend_from_slice(&header.serial.to_le_bytes());
    out.extend_from_slice(&header.epoch.to_le_bytes());
}

fn read_header(data: &[u8]) -> Header {
    Header {
        serial: u32_at(data, 0),
        epoch: u32_at(data, 4),
    }
}

/// Đọc u32 little-endian tại `offset`. Người gọi đã kiểm tra độ dài.
fn u32_at(data: &[u8], offset: usize) -> u32 {
    let raw: [u8; 4] = data[offset..offset + 4]
        .try_into()
        .expect("đã kiểm tra độ dài");
    u32::from_le_bytes(raw)
}

/// Đọc cờ 1 byte với hai giá trị hợp lệ.
fn flag(payload: &[u8], when_true: u8, when_false: u8) -> Result<bool, FrameError> {
    match payload {
        [b] if *b == when_true => Ok(true),
        [b] if *b == when_false => Ok(false),
        _ => Err(FrameError::BadData("byte điều khiển không hợp lệ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// serial 1234, epoch 1624963336: đúng ví dụ trong tài liệu.
    const HEADER: Header = Header {
        serial: 1234,
        epoch: 1_624_963_336,
    };
    const HEADER_BYTES: [u8; 8] = [0xD2, 0x04, 0x00, 0x00, 0x08, 0xF9, 0xDA, 0x60];

    /// Dựng khung mong đợi: 7E | len | cmd | header | payload | crc | 7F
    fn expected(len: u8, cmd: u8, payload: &[u8], crc: u8) -> Vec<u8> {
        let mut v = vec![START, len, cmd];
        v.extend_from_slice(&HEADER_BYTES);
        v.extend_from_slice(payload);
        v.push(crc);
        v.push(STOP);
        v
    }

    #[test]
    fn generic_frame_matches_doc_example() {
        // Ví dụ mục 3.1: Cmd 0x99, Data '1' (0x31) -> CRC 0xAB
        let frame = Frame {
            cmd: 0x99,
            data: vec![0x31],
        };
        let bytes = frame.encode().unwrap();
        assert_eq!(bytes, [0x7E, 0x03, 0x99, 0x31, 0xAB, 0x7F]);
        assert_eq!(Frame::decode(&bytes).unwrap(), frame);
    }

    #[test]
    fn requests_match_doc_examples() {
        let cases: Vec<(Request, Vec<u8>)> = vec![
            (
                Request::RemoteControl { on: true },
                expected(0x0B, 0x01, &[0x01], 0x96),
            ),
            (
                Request::AllowPump { allow: true },
                expected(0x0B, 0x02, &[0x00], 0x94),
            ),
            (
                Request::SetLimitMl(150_000),
                expected(0x0E, 0x03, &[0xF0, 0x49, 0x02, 0x00], 0x2B),
            ),
            (Request::ReadStatus, expected(0x0B, 0x04, &[0x00], 0x92)),
            (Request::PrintBill, expected(0x0B, 0x05, &[0x00], 0x93)),
            (Request::ReadStatusExt, expected(0x0B, 0x06, &[0x00], 0x90)),
        ];
        for (request, bytes) in cases {
            assert_eq!(
                encode_request(HEADER, &request),
                bytes,
                "encode {request:?}"
            );
            assert_eq!(
                decode_request(&bytes).unwrap(),
                (HEADER, request),
                "decode {request:?}"
            );
        }
    }

    #[test]
    fn allow_pump_values_are_inverted_compared_to_remote_control() {
        let on = encode_request(HEADER, &Request::RemoteControl { on: true });
        let allow = encode_request(HEADER, &Request::AllowPump { allow: true });
        assert_eq!(on[11], 0x01);
        assert_eq!(allow[11], 0x00);
    }

    #[test]
    fn ack_examples_from_doc() {
        // 0x01: thành công status 0x00 (CRC 0x97), thất bại status 0x01 (CRC 0x96)
        let ok = decode_response(&expected(0x0B, 0x01, &[0x00], 0x97)).unwrap();
        let fail = decode_response(&expected(0x0B, 0x01, &[0x01], 0x96)).unwrap();
        assert_eq!(
            ok,
            Response::Ack(Ack {
                cmd: 0x01,
                header: HEADER,
                status: 0
            })
        );
        assert!(matches!(fail, Response::Ack(a) if !a.is_ok()));

        // 0x03: thành công CRC 0x95, thất bại status 0x03 CRC 0x96
        assert!(matches!(
            decode_response(&expected(0x0B, 0x03, &[0x00], 0x95)).unwrap(),
            Response::Ack(a) if a.is_ok()
        ));
        assert!(matches!(
            decode_response(&expected(0x0B, 0x03, &[0x03], 0x96)).unwrap(),
            Response::Ack(a) if !a.is_ok()
        ));
    }

    /// Dữ liệu của ví dụ trả lời lệnh 0x04 trong tài liệu (mục 3.3.4.2).
    fn status_doc_frame(crc: u8) -> Vec<u8> {
        let mut payload = Vec::new();
        payload.extend_from_slice(&[0xF0, 0x49, 0x02, 0x00]); // đặt 150000 ml
        payload.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]); // đã bơm 0
        payload.extend_from_slice(&[0x9C, 0x13, 0x00, 0x00]); // lần bơm thứ 5020
        payload.push(0x01); // chờ
        expected(0x17, 0x04, &payload, crc)
    }

    #[test]
    fn status_example_in_doc_has_a_crc_typo() {
        // Tài liệu ghi CRC 0xBF nhưng XOR đúng ra là 0xBB (các ví dụ khác đều khớp).
        // Test này ghi lại sự lệch đó: xác nhận lại với thiết bị thật.
        assert_eq!(
            decode_response(&status_doc_frame(0xBF)),
            Err(FrameError::BadCrc {
                expected: 0xBB,
                got: 0xBF
            })
        );
    }

    #[test]
    fn status_with_computed_crc_decodes() {
        let response = decode_response(&status_doc_frame(0xBB)).unwrap();
        assert_eq!(
            response,
            Response::Status(StatusReport {
                header: HEADER,
                limit_ml: 150_000,
                dispensed_ml: 0,
                seq: 5020,
                state: DeviceState::Idle,
            })
        );
    }

    #[test]
    fn extended_status_round_trips() {
        let response = Response::StatusExt(StatusExtReport {
            base: StatusReport {
                header: HEADER,
                limit_ml: 20_000,
                dispensed_ml: 12_345,
                seq: 7,
                state: DeviceState::Pumping,
            },
            amount: 250_000,
            unit_price: 20_000,
            total_volume: 9_999_000,
            total_amount: 199_980_000,
        });
        assert_eq!(
            decode_response(&encode_response(&response)).unwrap(),
            response
        );
    }

    #[test]
    fn decode_rejects_malformed_frames() {
        let good = expected(0x0B, 0x04, &[0x00], 0x92);

        assert_eq!(Frame::decode(&[0x7E, 0x02]), Err(FrameError::TooShort));

        let mut bad_start = good.clone();
        bad_start[0] = 0x00;
        assert_eq!(Frame::decode(&bad_start), Err(FrameError::BadStart(0x00)));

        let mut bad_stop = good.clone();
        *bad_stop.last_mut().unwrap() = 0x00;
        assert_eq!(Frame::decode(&bad_stop), Err(FrameError::BadStop(0x00)));

        let truncated = &good[..good.len() - 1];
        assert!(matches!(
            Frame::decode(truncated),
            Err(FrameError::BadLength { .. })
        ));

        let mut bad_crc = good;
        let crc_index = bad_crc.len() - 2;
        bad_crc[crc_index] ^= 0xFF;
        assert!(matches!(
            Frame::decode(&bad_crc),
            Err(FrameError::BadCrc { .. })
        ));
    }

    #[test]
    fn decode_response_rejects_unknown_cmd_and_wrong_size() {
        let unknown = Frame {
            cmd: 0x77,
            data: vec![0; 9],
        }
        .encode()
        .unwrap();
        assert_eq!(decode_response(&unknown), Err(FrameError::UnknownCmd(0x77)));

        let short_status = Frame {
            cmd: 0x04,
            data: vec![0; 9],
        }
        .encode()
        .unwrap();
        assert!(matches!(
            decode_response(&short_status),
            Err(FrameError::BadData(_))
        ));
    }
}
