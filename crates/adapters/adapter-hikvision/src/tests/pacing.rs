//! Test phát đúng nhịp: dùng đồng hồ giả ghi lại các mốc, không ngủ thật.

use std::io::Read;
use std::sync::{Arc, Mutex};

use crate::pacing::{PacedReader, Ticker};

/// Ghi lại các mốc (mili giây từ lúc bắt đầu) mà reader chờ tới.
#[derive(Clone, Default)]
struct RecordingTicker {
    marks: Arc<Mutex<Vec<u64>>>,
}

impl Ticker for RecordingTicker {
    fn wait_until(&mut self, offset_ms: u64) {
        self.marks.lock().unwrap().push(offset_ms);
    }
}

/// mỗi lần đọc một khung 160 byte, khung `n` chờ tới mốc `n * 20 ms` (mốc tuyệt đối, không cộng dồn)
#[test]
fn announcer_sends_160_byte_frames_in_realtime_pacing() {
    let ticker = RecordingTicker::default();
    let marks = Arc::clone(&ticker.marks);
    let mut reader = PacedReader::new(vec![0xAB; 400], 160, 20, ticker);
    let mut buffer = [0u8; 1024]; // bộ đệm lớn hơn khung: reader vẫn chỉ đưa một khung mỗi lần

    let sizes: Vec<usize> = std::iter::from_fn(|| {
        let n = reader.read(&mut buffer).expect("không lỗi");
        (n > 0).then_some(n)
    })
    .collect();

    assert_eq!(sizes, vec![160, 160, 80]);
    assert_eq!(*marks.lock().unwrap(), vec![0, 20, 40]);
}

/// đọc hết cho đúng toàn bộ dữ liệu theo thứ tự
#[test]
fn paced_reader_returns_all_data_in_order() {
    let data: Vec<u8> = (0..=255u8).cycle().take(700).collect();
    let mut reader = PacedReader::new(data.clone(), 160, 20, RecordingTicker::default());

    let mut out = Vec::new();
    reader.read_to_end(&mut out).expect("không lỗi");

    assert_eq!(out, data);
}

/// bộ đệm nhỏ hơn khung thì đưa ít hơn, phần còn lại nằm ở lần đọc sau (không mất byte)
#[test]
fn a_small_buffer_gets_a_partial_frame_without_losing_bytes() {
    let mut reader = PacedReader::new(vec![1, 2, 3, 4, 5], 160, 20, RecordingTicker::default());
    let mut small = [0u8; 2];

    let first = reader.read(&mut small).expect("không lỗi");
    let second = reader.read(&mut small).expect("không lỗi");

    assert_eq!((first, second), (2, 2));
    assert_eq!(small, [3, 4]);
}

/// không có dữ liệu thì `Ok(0)` và không chờ gì
#[test]
fn empty_data_ends_immediately() {
    let ticker = RecordingTicker::default();
    let marks = Arc::clone(&ticker.marks);
    let mut reader = PacedReader::new(Vec::new(), 160, 20, ticker);

    assert_eq!(reader.read(&mut [0u8; 160]).expect("không lỗi"), 0);
    assert!(marks.lock().unwrap().is_empty());
}
