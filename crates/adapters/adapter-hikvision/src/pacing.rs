//! Phát âm thanh đúng nhịp thời gian thực: đưa từng khung (mặc định 160 byte mỗi 20 ms) vào kết nối, không dồn cục.
//!
//! Loa của máy chấm công phát ngay khi nhận, không có bộ đệm lớn: gửi nhanh hơn thời gian thực thì âm thanh bị cắt, chậm hơn thì giật. Vì vậy
//! khung thứ `n` phải đi đúng vào mốc `n * 20 ms` tính từ lúc bắt đầu (mốc **tuyệt đối**, không cộng dồn thời gian chờ, để không bị trôi).

use std::io::{self, Read};
use std::thread;
use std::time::{Duration, Instant};

/// Nơi chờ tới một mốc thời gian (tính từ lúc bắt đầu phát). Bản thật ngủ; bản giả trong test chỉ ghi lại mốc.
pub trait Ticker: Send {
    /// Chờ tới `offset_ms` mili giây kể từ lúc bắt đầu.
    fn wait_until(&mut self, offset_ms: u64);
}

/// Ticker thật: ngủ đến mốc tuyệt đối tính từ lúc tạo.
pub struct RealTicker {
    start: Instant,
}

impl RealTicker {
    /// Bắt đầu đếm từ bây giờ.
    #[must_use]
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
        }
    }
}

impl Default for RealTicker {
    fn default() -> Self {
        Self::new()
    }
}

impl Ticker for RealTicker {
    fn wait_until(&mut self, offset_ms: u64) {
        let target = Duration::from_millis(offset_ms);
        if let Some(remaining) = target.checked_sub(self.start.elapsed()) {
            thread::sleep(remaining);
        }
    }
}

/// Reader đưa dữ liệu ra từng khung đúng nhịp. Mỗi lần `read` trả tối đa một khung (`chunk` byte) và chờ tới mốc của khung đó trước.
pub struct PacedReader<T: Ticker> {
    data: Vec<u8>,
    position: usize,
    chunk: usize,
    interval_ms: u64,
    frames_sent: u64,
    ticker: T,
}

impl<T: Ticker> PacedReader<T> {
    /// `chunk` byte mỗi `interval_ms` mili giây (G.711 µ-law 8 kHz: 160 byte mỗi 20 ms).
    pub fn new(data: Vec<u8>, chunk: usize, interval_ms: u64, ticker: T) -> Self {
        Self {
            data,
            position: 0,
            chunk: chunk.max(1),
            interval_ms,
            frames_sent: 0,
            ticker,
        }
    }
}

impl<T: Ticker> Read for PacedReader<T> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let remaining = self.data.len().saturating_sub(self.position);
        if remaining == 0 || buffer.is_empty() {
            return Ok(0);
        }
        self.ticker.wait_until(self.frames_sent * self.interval_ms);
        let count = remaining.min(self.chunk).min(buffer.len());
        let end = self.position + count;
        let source = self.data.get(self.position..end).unwrap_or_default();
        if let Some(target) = buffer.get_mut(..count) {
            target.copy_from_slice(source);
        }
        self.position = end;
        self.frames_sent += 1;
        Ok(count)
    }
}
