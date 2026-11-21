//! Nhận sự kiện xác thực từ `alertStream` và cài `IdentitySource`.
//!
//! `alertStream` là một kết nối HTTP dài hạn, máy đẩy các phần `multipart/mixed` (mỗi sự kiện một phần JSON, có thể kèm ảnh). Module gồm:
//! - [`MultipartReader`]: tách các phần từ luồng byte (thuần, test bằng dữ liệu mẫu).
//! - [`process_stream`]: đọc luồng, bỏ phần không phải sự kiện, dịch bằng [`crate::event_mapper`], loại sự kiện trùng, và phát từng [`IdentityEvent`].
//! - [`HikvisionIdentitySource`]: chạy `process_stream` trong một luồng nền, tự nối lại khi đứt, và đưa sự kiện ra cho `next_event`.
//!
//! Chưa làm: **truy vấn bù `AcsEvent`** cho các sự kiện lỡ trong lúc đứt kết nối (xem README).

use std::collections::{HashSet, VecDeque};
use std::io::{self, BufRead, BufReader, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use station_core::{DurationMs, PortError, PortResult, TerminalId, TimeMs};
use station_ports::clock::Clock;
use station_ports::identity_source::{IdentityEvent, IdentitySource};

use crate::event_mapper::{Mapped, map_event, parse_device_time};
use crate::http::StreamOpener;

/// Một phần của luồng multipart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Part {
    /// Giá trị `Content-Type` của phần (rỗng nếu thiếu).
    pub(crate) content_type: String,
    /// Nội dung.
    pub(crate) body: Vec<u8>,
}

/// Đọc từng phần từ luồng `multipart`. Tự nhận dòng phân cách (boundary) từ dòng `--...` đầu tiên.
pub(crate) struct MultipartReader<R: Read> {
    reader: BufReader<R>,
    boundary: Option<String>,
    /// Đã lỡ đọc mất dòng phân cách mở đầu phần kế tiếp (khi thân không có Content-Length).
    at_boundary: bool,
    /// Đã gặp dòng kết thúc --boundary--.
    finished: bool,
}

impl<R: Read> MultipartReader<R> {
    pub(crate) fn new(reader: R) -> Self {
        Self {
            reader: BufReader::new(reader),
            boundary: None,
            at_boundary: false,
            finished: false,
        }
    }

    /// Đọc một dòng (không gồm `\r\n`). `None` khi hết luồng.
    fn read_line(&mut self) -> io::Result<Option<Vec<u8>>> {
        let mut line = Vec::new();
        if self.reader.read_until(b'\n', &mut line)? == 0 {
            return Ok(None);
        }
        while matches!(line.last(), Some(b'\n' | b'\r')) {
            line.pop();
        }
        Ok(Some(line))
    }

    /// Phần kế tiếp. `None` khi hết luồng hoặc gặp dòng kết thúc `--boundary--`.
    pub(crate) fn next_part(&mut self) -> io::Result<Option<Part>> {
        // 1) Tìm dòng phân cách mở đầu một phần (trừ khi phần trước đã đọc mất nó).
        if self.finished {
            return Ok(None);
        }
        let mut found = std::mem::take(&mut self.at_boundary);
        while !found {
            let Some(line) = self.read_line()? else {
                return Ok(None);
            };
            let text = String::from_utf8_lossy(&line).into_owned();
            if self.boundary.is_none() && text.starts_with("--") {
                self.boundary = Some(text.clone());
            }
            let Some(boundary) = self.boundary.as_deref() else {
                continue; // phần mở đầu trước boundary đầu tiên
            };
            if text == boundary {
                found = true;
            }
            if text == format!("{boundary}--") {
                self.finished = true;
                return Ok(None);
            }
        }

        // 2) Các header của phần, đến dòng trống.
        let mut content_type = String::new();
        let mut content_length: Option<usize> = None;
        loop {
            let Some(line) = self.read_line()? else {
                return Ok(None);
            };
            if line.is_empty() {
                break;
            }
            let text = String::from_utf8_lossy(&line).into_owned();
            if let Some((name, value)) = text.split_once(':') {
                match name.trim().to_ascii_lowercase().as_str() {
                    "content-type" => content_type = value.trim().to_string(),
                    "content-length" => content_length = value.trim().parse().ok(),
                    _ => {}
                }
            }
        }

        // 3) Thân: đúng `Content-Length` byte nếu có, không thì đến dòng phân cách kế tiếp.
        let body = match content_length {
            Some(length) => {
                let mut body = vec![0u8; length];
                self.reader.read_exact(&mut body)?;
                body
            }
            None => self.read_until_boundary()?,
        };
        Ok(Some(Part { content_type, body }))
    }

    /// Đọc thân đến dòng phân cách kế tiếp (không có Content-Length).
    fn read_until_boundary(&mut self) -> io::Result<Vec<u8>> {
        let boundary = self.boundary.clone().unwrap_or_default();
        let mut body = Vec::new();
        loop {
            let mut line = Vec::new();
            if self.reader.read_until(b'\n', &mut line)? == 0 {
                break;
            }
            if line.starts_with(boundary.as_bytes()) {
                // Đã đọc mất dòng phân cách của phần kế tiếp: ghi nhớ để `next_part` bắt đầu từ header của phần đó.
                if String::from_utf8_lossy(&line).trim_end() == format!("{boundary}--") {
                    self.finished = true;
                } else {
                    self.at_boundary = true;
                }
                break;
            }
            body.extend_from_slice(&line);
        }
        while matches!(body.last(), Some(b'\n' | b'\r')) {
            body.pop();
        }
        Ok(body)
    }
}

/// Bộ nhớ chống trùng: nhớ `cap` số thứ tự sự kiện gần nhất.
pub(crate) struct Dedup {
    order: VecDeque<u64>,
    seen: HashSet<u64>,
    cap: usize,
}

impl Dedup {
    pub(crate) fn new(cap: usize) -> Self {
        Self {
            order: VecDeque::new(),
            seen: HashSet::new(),
            cap: cap.max(1),
        }
    }

    /// `true` nếu đây là lần đầu thấy `serial`; ghi nhớ nó.
    pub(crate) fn first_time(&mut self, serial: u64) -> bool {
        if !self.seen.insert(serial) {
            return false;
        }
        self.order.push_back(serial);
        if self.order.len() > self.cap {
            if let Some(oldest) = self.order.pop_front() {
                self.seen.remove(&oldest);
            }
        }
        true
    }
}

/// Tuổi tối đa của một sự kiện xác thực (theo giờ máy so với giờ ta). Cũ hơn thì là quẹt đã qua, không dùng để mở khóa.
const MAX_EVENT_AGE_MS: i64 = 15_000;

/// Sự kiện có giờ máy cũ hơn [`MAX_EVENT_AGE_MS`] so với `now`. Không có giờ hoặc không đọc được giờ thì không kết luận được là cũ.
fn is_stale(device_time: Option<&str>, now: TimeMs) -> bool {
    let Some(event_ms) = device_time.and_then(parse_device_time) else {
        return false;
    };
    let now_ms = i64::try_from(now.0).unwrap_or(i64::MAX);
    now_ms.saturating_sub(event_ms) > MAX_EVENT_AGE_MS
}

/// Đọc một luồng đến hết, phát từng sự kiện xác thực qua `emit`.
///
/// Phần không phải JSON (ảnh, XML) và sự kiện không phải xác thực bị bỏ. Sự kiện hỏng (thiếu mã số) bị bỏ, không làm dừng luồng.
/// Sự kiện có cùng `serialNo` đã thấy thì không phát lại.
pub(crate) fn process_stream<R: Read>(
    reader: R,
    terminal: &TerminalId,
    clock: &dyn Clock,
    dedup: &mut Dedup,
    emit: &mut dyn FnMut(IdentityEvent),
) -> io::Result<()> {
    let mut parts = MultipartReader::new(reader);
    while let Some(part) = parts.next_part()? {
        if !part.content_type.to_ascii_lowercase().contains("json") {
            continue;
        }
        let Ok(text) = String::from_utf8(part.body) else {
            continue;
        };
        let Ok(Mapped::Identity {
            credential,
            serial,
            time,
        }) = map_event(&text)
        else {
            continue;
        };
        if let Some(serial) = serial {
            if !dedup.first_time(serial) {
                continue;
            }
        }
        // Máy gửi dồn các lần quẹt cũ chưa giao khi ta nối luồng. Quẹt cũ KHÔNG được mở khóa bộ số (không còn ai đứng đó): bỏ.
        if is_stale(time.as_deref(), clock.now()) {
            continue;
        }
        emit(IdentityEvent {
            terminal: terminal.clone(),
            credential,
            received_at: clock.now(),
            terminal_serial: serial,
            terminal_time: time,
        });
    }
    Ok(())
}

/// Luồng sự kiện của một máy chấm công. Giữ một luồng nền; hủy đối tượng này thì luồng nền dừng ở lần kiểm tra kế tiếp.
pub struct HikvisionIdentitySource {
    receiver: Receiver<PortResult<IdentityEvent>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl HikvisionIdentitySource {
    /// Chạy luồng nền: mở `opener`, đọc sự kiện, đứt thì báo lỗi một lần rồi chờ `reconnect_delay` và nối lại.
    pub fn start(
        terminal: TerminalId,
        opener: Box<dyn StreamOpener>,
        clock: Arc<dyn Clock>,
        reconnect_delay: DurationMs,
    ) -> Self {
        let (sender, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let worker = thread::spawn(move || {
            let mut dedup = Dedup::new(512);
            while !worker_stop.load(Ordering::Relaxed) {
                let error = match opener.open() {
                    Ok(stream) => {
                        let mut emit = |event: IdentityEvent| {
                            let _ = sender.send(Ok(event));
                        };
                        let reason = match process_stream(
                            stream,
                            &terminal,
                            clock.as_ref(),
                            &mut dedup,
                            &mut emit,
                        ) {
                            Ok(()) => "đã kết thúc".to_string(),
                            Err(error) => format!("bị đứt: {error}"),
                        };
                        PortError::unavailable(format!(
                            "alertStream của {} {reason}",
                            terminal.as_str()
                        ))
                    }
                    Err(error) => error,
                };
                if sender.send(Err(error)).is_err() {
                    return; // không còn ai nghe
                }
                sleep_unless_stopped(reconnect_delay, &worker_stop);
            }
        });
        Self {
            receiver,
            stop,
            worker: Some(worker),
        }
    }
}

/// Ngủ `delay`, nhưng thức dậy sớm nếu `stop` được bật.
fn sleep_unless_stopped(delay: DurationMs, stop: &AtomicBool) {
    let mut left = delay.0;
    while left > 0 && !stop.load(Ordering::Relaxed) {
        let step = left.min(100);
        thread::sleep(Duration::from_millis(step));
        left -= step;
    }
}

impl IdentitySource for HikvisionIdentitySource {
    fn next_event(&mut self, timeout: DurationMs) -> PortResult<Option<IdentityEvent>> {
        match self.receiver.recv_timeout(Duration::from_millis(timeout.0)) {
            Ok(Ok(event)) => Ok(Some(event)),
            Ok(Err(error)) => Err(error),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => {
                Err(PortError::unavailable("luồng sự kiện đã dừng"))
            }
        }
    }
}

impl Drop for HikvisionIdentitySource {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Không `join`: luồng nền có thể đang chờ đọc mạng (tối đa 120 s); nó tự thoát ở lần kiểm tra `stop` kế tiếp.
        drop(self.worker.take());
    }
}
