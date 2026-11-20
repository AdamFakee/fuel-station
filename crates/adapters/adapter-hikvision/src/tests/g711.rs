//! Test mã hóa G.711 µ-law.

use crate::g711::{encode_pcm16, linear_to_ulaw, silence, tone};

/// mẫu PCM -> µ-law đúng giá trị chuẩn
#[test]
fn g711_encodes_known_samples() {
    let cases: [(i16, u8); 7] = [
        (0, 0xFF), // im lặng
        (1000, 0xCE),
        (-1000, 0x4E),   // cùng biên độ, bit dấu khác
        (32_767, 0x80),  // dương lớn nhất
        (-32_768, 0x00), // âm lớn nhất
        (8, 0xFE),
        (-8, 0x7E),
    ];

    for (sample, expected) in cases {
        assert_eq!(linear_to_ulaw(sample), expected, "mẫu {sample}");
    }
}

/// mã hóa cả đoạn: mỗi mẫu một byte, giữ thứ tự
#[test]
fn encoding_a_buffer_gives_one_byte_per_sample_in_order() {
    let encoded = encode_pcm16(&[0, 1000, -1000]);

    assert_eq!(encoded, vec![0xFF, 0xCE, 0x4E]);
}

/// bíp 8 kHz: 300 ms là 2400 byte (15 khung 160 byte); có nội dung chứ không toàn im lặng
#[test]
fn a_tone_has_the_right_length_and_is_not_silence() {
    let beep = tone(1000, 300, 12_000);

    assert_eq!(beep.len(), 2_400);
    assert_eq!(beep.len() % 160, 0);
    assert!(beep.iter().any(|&b| b != 0xFF));
}

/// khoảng lặng toàn `0xFF`
#[test]
fn silence_is_all_ff() {
    let quiet = silence(100);

    assert_eq!(quiet.len(), 800);
    assert!(quiet.iter().all(|&b| b == 0xFF));
}
