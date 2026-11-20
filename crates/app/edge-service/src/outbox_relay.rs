//! Đẩy outbox lên cloud: lấy các dòng đến hạn, gửi qua `CloudSink`, đánh dấu kết quả.
//!
//! - Gửi **ít nhất một lần**; phía nhận loại trùng bằng `idempotency_key` (đã là `id` của envelope).
//! - Thành công: đánh dấu đã gửi.
//! - Lỗi tạm thời (`Timeout`, `Unavailable`): lùi lịch tăng dần (cùng công thức với `sync-fsm`); quá số lần thì `dead`.
//! - Bị từ chối (`Rejected`, `InvalidData`...): thử lại y nguyên vẫn hỏng nên `dead` ngay (cảnh báo, giữ lại, không tự xóa).
//! - Một dòng lỗi không chặn các dòng sau.
//! - Hỏng ở đây không ảnh hưởng vòng điều khiển cột bơm: relay chạy độc lập và chỉ ghi log.

use std::sync::Arc;

use station_core::{DurationMs, PortError};
use station_ports::clock::Clock;
use station_ports::cloud_sink::{CloudSink, Envelope};
use station_ports::outbox_queue::{Failure, OutboxQueue, OutboxRow};
use sync_fsm::SyncPolicy;

use crate::wiring::Ports;

/// Thiết lập của relay.
#[derive(Debug, Clone)]
pub struct RelaySettings {
    /// Số dòng lấy mỗi vòng.
    pub batch: usize,
    /// Chờ sau lần lỗi đầu tiên (gấp đôi mỗi lần).
    pub base_backoff: DurationMs,
    /// Chờ tối đa giữa hai lần thử.
    pub max_backoff: DurationMs,
    /// Số lần lỗi thì thôi, đánh dấu `dead`.
    pub max_attempts: u32,
}

impl Default for RelaySettings {
    /// 50 dòng mỗi vòng; 5 giây, gấp đôi, tối đa 1 giờ; 12 lần lỗi thì `dead`.
    fn default() -> Self {
        Self {
            batch: 50,
            base_backoff: DurationMs::from_secs(5),
            max_backoff: DurationMs::from_secs(3_600),
            max_attempts: 12,
        }
    }
}

/// Kết quả một vòng.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RelayReport {
    /// Số dòng đã gửi.
    pub sent: usize,
    /// Số dòng lỗi tạm thời, hẹn thử lại.
    pub postponed: usize,
    /// Số dòng bỏ cuộc (`dead`).
    pub dead: usize,
}

/// Relay outbox.
pub struct OutboxRelay {
    outbox: Arc<dyn OutboxQueue>,
    cloud: Arc<dyn CloudSink>,
    clock: Arc<dyn Clock>,
    settings: RelaySettings,
}

impl OutboxRelay {
    /// Tạo relay từ các port dùng chung.
    #[must_use]
    pub fn new(ports: &Ports, settings: RelaySettings) -> Self {
        Self {
            outbox: Arc::clone(&ports.outbox),
            cloud: Arc::clone(&ports.cloud),
            clock: Arc::clone(&ports.clock),
            settings,
        }
    }

    /// Một vòng: lấy các dòng đến hạn và gửi từng dòng.
    pub fn run_once(&self) -> RelayReport {
        let now = self.clock.now();
        let rows = match self.outbox.due(now, self.settings.batch) {
            Ok(rows) => rows,
            Err(error) => {
                log::error!("relay: không đọc được outbox: {error}");
                return RelayReport::default();
            }
        };
        let mut report = RelayReport::default();
        for row in rows {
            let envelope = Envelope {
                id: row.idempotency_key.clone(),
                topic: row.topic.clone(),
                version: 1,
                occurred_at: row.created_at,
                payload: row.payload.clone(),
            };
            match self.cloud.publish(&envelope) {
                Ok(()) => {
                    if let Err(error) = self.outbox.mark_sent(row.id, self.clock.now()) {
                        log::error!(
                            "relay: gửi được nhưng không đánh dấu được {}: {error}",
                            row.id.0
                        );
                    }
                    report.sent += 1;
                }
                Err(error) => self.fail(&row, &error, &mut report),
            }
        }
        report
    }

    fn fail(&self, row: &OutboxRow, error: &PortError, report: &mut RelayReport) {
        let now = self.clock.now();
        let attempt = row.attempts.saturating_add(1);
        let failure = if error.is_retryable() && attempt < self.settings.max_attempts {
            let policy = SyncPolicy {
                base_backoff: self.settings.base_backoff,
                max_backoff: self.settings.max_backoff,
                ..SyncPolicy::default()
            };
            Failure::RetryAt(now.saturating_add(sync_fsm::backoff_delay(&policy, attempt)))
        } else {
            Failure::GiveUp
        };
        if let Err(mark_error) = self
            .outbox
            .mark_failed(row.id, error.message(), failure, now)
        {
            log::error!(
                "relay: không đánh dấu được lỗi của {}: {mark_error}",
                row.id.0
            );
            return;
        }
        match failure {
            Failure::RetryAt(_) => {
                log::warn!(
                    "relay: gửi {} lỗi, sẽ thử lại: {error}",
                    row.idempotency_key
                );
                report.postponed += 1;
            }
            Failure::GiveUp => {
                log::error!("relay: bỏ cuộc với {} (dead): {error}", row.idempotency_key);
                report.dead += 1;
            }
        }
    }
}
