//! `FakeIdentitySource`: luồng credential do test nạp vào, phát đúng thứ tự.
//!
//! `FakeIdentitySource::new()` trả về hai nửa: nguồn (đưa cho hệ thống) và [`IdentityHandle`] (test giữ để nạp sự kiện hoặc giả lập mất kết nối).
//! Cả hai dùng chung một hàng đợi, nên [`IdentityHandle::source`] tạo thêm được một nguồn mới đọc cùng hàng đợi (khi hệ thống dựng lại luồng của máy).
//! `next_event(timeout)` chờ thật tối đa `timeout` như bản thật; với `timeout = 0` thì trả ngay.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use station_core::{Credential, DurationMs, PortError, PortResult, TerminalId, TimeMs};
use station_ports::identity_source::{IdentityEvent, IdentitySource};

#[derive(Default)]
struct Shared {
    queue: Mutex<VecDeque<PortResult<IdentityEvent>>>,
    arrived: Condvar,
}

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, VecDeque<PortResult<IdentityEvent>>> {
        self.queue
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn push(&self, item: PortResult<IdentityEvent>) {
        self.lock().push_back(item);
        self.arrived.notify_all();
    }
}

/// Nguồn sự kiện giả của một máy chấm công.
pub struct FakeIdentitySource {
    shared: Arc<Shared>,
}

/// Đầu nạp của test.
#[derive(Clone)]
pub struct IdentityHandle {
    shared: Arc<Shared>,
    terminal: TerminalId,
}

impl FakeIdentitySource {
    /// Tạo nguồn cho máy `terminal`.
    #[must_use]
    pub fn new(terminal: TerminalId) -> (Self, IdentityHandle) {
        let shared = Arc::new(Shared::default());
        (
            Self {
                shared: Arc::clone(&shared),
            },
            IdentityHandle { shared, terminal },
        )
    }
}

impl IdentityHandle {
    /// Một nguồn mới đọc cùng hàng đợi (dùng khi hệ thống dựng lại luồng của máy).
    #[must_use]
    pub fn source(&self) -> FakeIdentitySource {
        FakeIdentitySource {
            shared: Arc::clone(&self.shared),
        }
    }

    /// Nạp một sự kiện đầy đủ.
    pub fn push(&self, event: IdentityEvent) {
        self.shared.push(Ok(event));
    }

    /// Nạp một lần xuất trình credential, nhận lúc `at` (đồng hồ của ta). `serial` là số thứ tự sự kiện của máy.
    pub fn present(&self, credential: Credential, at: TimeMs, serial: u64) {
        self.push(IdentityEvent {
            terminal: self.terminal.clone(),
            credential,
            received_at: at,
            terminal_serial: Some(serial),
            terminal_time: None,
        });
    }

    /// Giả lập mất kết nối: lần `next_event` kế tiếp trả `Unavailable`.
    pub fn disconnect(&self) {
        self.shared
            .push(Err(PortError::unavailable("mất kết nối alertStream (giả)")));
    }
}

impl IdentitySource for FakeIdentitySource {
    fn next_event(&mut self, timeout: DurationMs) -> PortResult<Option<IdentityEvent>> {
        let mut queue = self.shared.lock();
        if queue.is_empty() && timeout.0 > 0 {
            let (guard, _) = self
                .shared
                .arrived
                .wait_timeout(queue, Duration::from_millis(timeout.0))
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            queue = guard;
        }
        match queue.pop_front() {
            Some(Ok(event)) => Ok(Some(event)),
            Some(Err(error)) => Err(error),
            None => Ok(None),
        }
    }
}
