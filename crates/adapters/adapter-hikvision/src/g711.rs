//! Âm thanh cho loa của máy chấm công: đổi PCM 16 bit sang G.711 µ-law (8 kHz, một byte mỗi mẫu) và sinh tiếng bíp.
//!
//! Máy nhận âm thanh qua TwoWayAudio theo khung 160 byte mỗi 20 ms (8000 mẫu mỗi giây), xem [`crate::announcer`].

/// Tốc độ lấy mẫu của kênh âm thanh (mẫu mỗi giây).
pub(crate) const SAMPLE_RATE: u32 = 8_000;

const BIAS: i32 = 0x84;
const CLIP: i32 = 32_635;

/// Một mẫu PCM 16 bit sang một byte µ-law (thuật toán chuẩn của Sun/ITU G.711).
pub(crate) fn linear_to_ulaw(sample: i16) -> u8 {
    let value = i32::from(sample);
    let sign: i32 = if value < 0 { 0x80 } else { 0 };
    let magnitude = value.abs().min(CLIP) + BIAS;

    // Số mũ = vị trí bit cao nhất của (magnitude >> 7), từ 0 đến 7.
    let mut exponent = 7;
    let mut mask = 0x4000;
    while exponent > 0 && magnitude & mask == 0 {
        exponent -= 1;
        mask >>= 1;
    }
    let mantissa = (magnitude >> (exponent + 3)) & 0x0F;
    let byte = !(sign | (exponent << 4) | mantissa) & 0xFF;
    u8::try_from(byte).unwrap_or(0)
}

/// Cả đoạn PCM 16 bit sang µ-law.
pub(crate) fn encode_pcm16(samples: &[i16]) -> Vec<u8> {
    samples.iter().copied().map(linear_to_ulaw).collect()
}

/// Một tiếng bíp hình sin `frequency_hz` kéo dài `duration_ms`, biên độ `amplitude` (tối đa 32767), đã mã hóa µ-law.
pub(crate) fn tone(frequency_hz: u32, duration_ms: u32, amplitude: i16) -> Vec<u8> {
    let count = SAMPLE_RATE * duration_ms / 1000;
    let step = 2.0 * std::f64::consts::PI * f64::from(frequency_hz) / f64::from(SAMPLE_RATE);
    let samples: Vec<i16> = (0..count)
        .map(|n| (f64::from(amplitude) * (step * f64::from(n)).sin()) as i16)
        .collect();
    encode_pcm16(&samples)
}

/// Khoảng lặng `duration_ms` (µ-law của mẫu 0 là `0xFF`).
pub(crate) fn silence(duration_ms: u32) -> Vec<u8> {
    vec![0xFF; usize::try_from(SAMPLE_RATE * duration_ms / 1000).unwrap_or(0)]
}
