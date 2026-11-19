//! BÀI TẬP 7: byte, hex, CRC, dựng khung (ôn bài l11)
//!
//! Chạy:  cargo test -p sandbox ex07
//! Đáp án tham khảo: sandbox/solutions/ex07_bytes.rs.txt

/// Đổi chuỗi hex cách nhau bởi khoảng trắng thành byte: `"7E 0B 04"` -> `[0x7E, 0x0B, 0x04]`.
/// Chuỗi rỗng cho ra danh sách rỗng. Phần tử không phải hex hợp lệ (hoặc > 0xFF) thì trả `Err`.
pub fn parse_hex(text: &str) -> Result<Vec<u8>, String> {
    todo!(
        "gợi ý: split_whitespace(), u8::from_str_radix(phần, 16), map_err, collect::<Result<Vec<_>, _>>()"
    )
}

/// XOR tất cả các byte (cách tính CRC của Montech).
pub fn xor_crc(bytes: &[u8]) -> u8 {
    todo!("gợi ý: bytes.iter().fold(0, |acc, b| acc ^ b)")
}

/// Dựng khung lệnh "đọc trạng thái" (cmd 0x04) của Montech:
///
/// `7E | Length | 04 | serial(4, little-endian) | epoch(4, little-endian) | 00 | CRC | 7F`
///
/// Length = số byte từ Cmd đến CRC. CRC = XOR các byte từ Length đến hết Data.
pub fn build_read_status(serial: u32, epoch: u32) -> Vec<u8> {
    todo!("gợi ý: vec![0x7E, length, 0x04], extend_from_slice(&serial.to_le_bytes()), ...")
}

// ================= TEST (đừng sửa phần dưới) =================
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex() {
        assert_eq!(parse_hex("7E 0B 04"), Ok(vec![0x7E, 0x0B, 0x04]));
        assert_eq!(parse_hex("  ff   00 "), Ok(vec![0xFF, 0x00]));
        assert_eq!(parse_hex(""), Ok(vec![]));
    }

    #[test]
    fn rejects_bad_hex() {
        assert!(parse_hex("7E ZZ").is_err());
        assert!(parse_hex("100").is_err()); // 0x100 không vừa u8
        assert!(parse_hex("7E,0B").is_err());
    }

    #[test]
    fn crc_matches_doc_example() {
        // Ví dụ trong tài liệu Montech: Length 03, Cmd 99, Data 31 -> CRC AB
        assert_eq!(xor_crc(&[0x03, 0x99, 0x31]), 0xAB);
        assert_eq!(xor_crc(&[]), 0);
    }

    #[test]
    fn builds_the_documented_read_status_frame() {
        let expected = parse_hex("7E 0B 04 D2 04 00 00 08 F9 DA 60 00 92 7F").unwrap();
        assert_eq!(build_read_status(1234, 1_624_963_336), expected);
    }

    #[test]
    fn frame_for_another_serial_has_a_valid_crc() {
        let frame = build_read_status(5678, 1_700_000_000);
        assert_eq!(frame.len(), 14);
        assert_eq!(frame[0], 0x7E);
        assert_eq!(frame[13], 0x7F);
        assert_eq!(frame[12], xor_crc(&frame[1..12]));
    }
}
