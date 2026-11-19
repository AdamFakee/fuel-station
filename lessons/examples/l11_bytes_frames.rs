//! BÀI 11 — Byte, little-endian, CRC và dựng khung RS-485
//!
//! Chạy:  cargo run -p lessons --example l11_bytes_frames
//!
//! Đây là nền để tự viết `crates/domain/montech-codec`. Khung Montech:
//!   0x7E | Length | Cmd | Data... | CRC | 0x7F
//!   Length = số byte từ Cmd đến CRC; CRC = XOR các byte từ Length đến hết Data.

const START: u8 = 0x7E;
const STOP: u8 = 0x7F;

/// XOR tất cả byte. `fold(giá_trị_đầu, |tích_luỹ, phần_tử| ...)` gộp cả dãy thành một giá trị.
fn xor_crc(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |acc, b| acc ^ b)
}

/// Dựng khung gói tin Montech hoàn chỉnh: 7E | Length | Cmd | Data | CRC | 7F
fn build_frame(cmd: u8, data: &[u8]) -> Vec<u8> {
    let mut frame = vec![START, (data.len() + 2) as u8, cmd];
    frame.extend_from_slice(data);
    let crc = xor_crc(&frame[1..]); // từ Length đến hết Data
    frame.push(crc);
    frame.push(STOP);
    frame
}

#[derive(Debug, PartialEq)]
enum ParseError {
    TooShort,
    BadStart,
    BadStop,
    BadLength,
    BadCrc { expected: u8, got: u8 },
}

/// Trả về (cmd, data) mượn từ `bytes` nên không phải copy (Zero-copy parsing).
fn parse_frame(bytes: &[u8]) -> Result<(u8, &[u8]), ParseError> {
    if bytes.len() < 5 {
        return Err(ParseError::TooShort);
    }
    if bytes[0] != START {
        return Err(ParseError::BadStart);
    }
    if bytes[bytes.len() - 1] != STOP {
        return Err(ParseError::BadStop);
    }
    if bytes.len() != bytes[1] as usize + 3 {
        return Err(ParseError::BadLength);
    }
    let crc_index = bytes.len() - 2;
    let expected = xor_crc(&bytes[1..crc_index]);
    let got = bytes[crc_index];
    if expected != got {
        return Err(ParseError::BadCrc { expected, got });
    }
    Ok((bytes[2], &bytes[3..crc_index]))
}

/// Chuyển mảng byte -> chuỗi HEX dễ đọc: [0x7E, 0x0B] -> "7E 0B"
fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Chuyển chuỗi HEX "7E 0B 04" ngược lại thành Vec<u8>
fn parse_hex(hex_str: &str) -> Vec<u8> {
    hex_str
        .split_whitespace()
        .filter_map(|s| u8::from_str_radix(s, 16).ok())
        .collect()
}

// ============================================================================
// MÔ PHỎNG: THUẬT TOÁN QUÉT STREAM CỔNG COM (XỬ LÝ DỮ LIỆU BỊ CẮT VỤN & DÍNH CHÙM)
// ============================================================================
struct ComPortScanner {
    buffer: Vec<u8>,
}

impl ComPortScanner {
    fn new() -> Self {
        Self { buffer: Vec::new() }
    }

    /// Nhận thêm mẩu byte đọc được từ cổng COM đổ vào buffer
    fn feed(&mut self, chunk: &[u8]) {
        self.buffer.extend_from_slice(chunk);
    }

    /// Quét tìm 1 gói tin hoàn chỉnh: 7E [Len] [Cmd] ... [CRC] 7F
    fn poll_next_frame(&mut self) -> Option<Vec<u8>> {
        loop {
            // 1. Tìm byte bắt đầu 0x7E
            let start_pos = self.buffer.iter().position(|&b| b == START)?;

            // Vứt bỏ rác nhiễu nằm trước 0x7E
            if start_pos > 0 {
                self.buffer.drain(0..start_pos);
            }

            if self.buffer.len() < 5 {
                return None; // Chưa đủ dài tối thiểu, chờ cổng COM nhận tiếp
            }

            let length = self.buffer[1] as usize;
            let full_frame_len = length + 3; // START (1) + LENGTH (1) + STOP (1) + content (length)

            if self.buffer.len() < full_frame_len {
                return None; // Gói tin chưa về đủ số byte, tiếp tục chờ
            }

            // Kiểm tra byte kết thúc có phải 0x7F không
            if self.buffer[full_frame_len - 1] == STOP {
                // Tách nguyên vẹn 1 khung frame ra khỏi buffer
                let frame: Vec<u8> = self.buffer.drain(0..full_frame_len).collect();
                return Some(frame);
            } else {
                // 0x7E này bị nhiễu sai, bỏ qua và quét tiếp byte sau
                self.buffer.remove(0);
            }
        }
    }
}

fn main() {
    println!("=== BÀI 11: BYTE, RS-485 FRAMING VÀ QUÉT CỔNG COM ===\n");

    // 1. Số -> byte. Montech dùng LITTLE-ENDIAN: byte thấp đứng trước.
    let serial: u32 = 1234; // = 0x000004D2
    let le = serial.to_le_bytes();
    println!("1. Chuyển đổi Endian:");
    println!("   Số 1234 little-endian = {}", hex(&le)); // D2 04 00 00
    println!("   Số 1234 big-endian    = {}", hex(&serial.to_be_bytes())); // 00 00 04 D2

    // 2. Dựng khung lệnh "Đọc trạng thái" (Cmd 0x04)
    println!("\n2. Dựng khung lệnh 0x04 (Đọc trạng thái):");
    let epoch: u32 = 1_624_963_336;
    let mut payload = Vec::new();
    payload.extend_from_slice(&serial.to_le_bytes()); // 4 byte serial cây xăng
    payload.extend_from_slice(&epoch.to_le_bytes()); // 4 byte timestamp
    payload.push(0x00); // 1 byte sub-type

    let frame = build_frame(0x04, &payload);
    println!("   Khung đóng gói: {}", hex(&frame));
    assert_eq!(hex(&frame), "7E 0B 04 D2 04 00 00 08 F9 DA 60 00 92 7F");

    // 3. Giải mã khung
    println!("\n3. Giải mã khung (Parse frame):");
    let (cmd, body) = parse_frame(&frame).unwrap();
    println!("   Cmd = {cmd:#04X}, Data = {}", hex(body));

    // 4. BÀI TẬP: Lệnh SetLimit (0x03) cho 150 lít (150.000 ml)
    println!("\n4. BÀI TẬP 1: Dựng khung lệnh SetLimit (0x03) cho 150 lít (150.000 ml):");
    let limit_ml: u32 = 150_000;
    let mut limit_payload = Vec::new();
    limit_payload.extend_from_slice(&serial.to_le_bytes()); // 4 byte serial
    limit_payload.extend_from_slice(&limit_ml.to_le_bytes()); // 4 byte số lượng ml
    let limit_frame = build_frame(0x03, &limit_payload);
    println!("   Khung SetLimit 150L = {}", hex(&limit_frame));

    // 5. BÀI TẬP: Parse chuỗi Hex thành Byte
    println!("\n5. BÀI TẬP 2: Parse chuỗi Hex thành Vec<u8>:");
    let parsed_bytes = parse_hex("7E 0B 04 D2 04 00 00 08 F9 DA 60 00 92 7F");
    assert_eq!(parsed_bytes, frame);
    println!(
        "   Đã parse thành công {} bytes từ chuỗi Hex!",
        parsed_bytes.len()
    );

    // 6. MÔ PHỎNG QUÉT CỔNG COM (Đọc stream thực tế):
    println!("\n6. MÔ PHỎNG QUÉT DỮ LIỆU TỪ CỔNG COM:");
    let mut scanner = ComPortScanner::new();

    // Giả lập: Cổng COM nhận mẩu dữ liệu 1 (bị cắt vụn giữa chừng):
    println!("   --> Cổng COM nhận đợt 1 (chưa đủ gói): [Rác: FF, FE] + [7E 0B 04 D2]");
    scanner.feed(&[0xFF, 0xFE, 0x7E, 0x0B, 0x04, 0xD2]);
    println!("       Kiểm tra frame: {:?}", scanner.poll_next_frame()); // None vì chưa đủ!

    // Giả lập: Cổng COM nhận tiếp mẩu dữ liệu 2 (phần còn lại của gói + dính luôn gói tiếp theo):
    println!("   --> Cổng COM nhận đợt 2: [04 00 00 08 F9 DA 60 00 92 7F] (hoàn thành gói 1!)");
    scanner.feed(&[0x04, 0x00, 0x00, 0x08, 0xF9, 0xDA, 0x60, 0x00, 0x92, 0x7F]);

    if let Some(valid_frame) = scanner.poll_next_frame() {
        println!(
            "   🎯 ĐÃ BẮT ĐƯỢC GÓI HOÀN CHỈNH TỪ CỔNG COM: {}",
            hex(&valid_frame)
        );
        let (c, d) = parse_frame(&valid_frame).unwrap();
        println!("      => Lệnh: {c:#04X}, Dữ liệu: {}", hex(d));
    }
}
