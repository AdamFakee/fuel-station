//! Unit test của port `OutboxQueue`: bản giả thực hiện đúng các luật của hàng đợi (đến hạn, lùi lịch, `dead`, trạng thái cuối).

use std::sync::Mutex;

use station_core::{ErrorKind, PortError};

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Status {
    Pending,
    Sent,
    Dead,
}

struct Row {
    row: OutboxRow,
    status: Status,
    next_attempt_at: TimeMs,
}

struct InMemoryOutbox {
    rows: Mutex<Vec<Row>>,
}

impl InMemoryOutbox {
    fn with_pending(count: i64) -> Self {
        let rows = (1..=count)
            .map(|n| Row {
                row: OutboxRow {
                    id: OutboxId(n),
                    idempotency_key: format!("sale:1234:{n}"),
                    topic: "sale.completed".to_string(),
                    payload: "{}".to_string(),
                    created_at: TimeMs(0),
                    attempts: 0,
                },
                status: Status::Pending,
                next_attempt_at: TimeMs(0),
            })
            .collect();
        Self {
            rows: Mutex::new(rows),
        }
    }

    fn status_of(&self, id: OutboxId) -> Status {
        let rows = self.rows.lock().unwrap();
        rows.iter()
            .find(|r| r.row.id == id)
            .expect("có dòng")
            .status
    }
}

fn not_found() -> PortError {
    PortError::not_found("không có dòng outbox")
}

impl OutboxQueue for InMemoryOutbox {
    fn due(&self, now: TimeMs, limit: usize) -> PortResult<Vec<OutboxRow>> {
        let rows = self.rows.lock().unwrap();
        Ok(rows
            .iter()
            .filter(|r| r.status == Status::Pending && r.next_attempt_at <= now)
            .take(limit)
            .map(|r| r.row.clone())
            .collect())
    }

    fn mark_sent(&self, id: OutboxId, _at: TimeMs) -> PortResult<()> {
        let mut rows = self.rows.lock().unwrap();
        let row = rows
            .iter_mut()
            .find(|r| r.row.id == id)
            .ok_or_else(not_found)?;
        row.status = Status::Sent;
        Ok(())
    }

    fn mark_failed(
        &self,
        id: OutboxId,
        _error: &str,
        failure: Failure,
        _at: TimeMs,
    ) -> PortResult<()> {
        let mut rows = self.rows.lock().unwrap();
        let row = rows
            .iter_mut()
            .find(|r| r.row.id == id)
            .ok_or_else(not_found)?;
        if row.status == Status::Sent {
            return Err(PortError::conflict("dòng đã gửi rồi"));
        }
        row.row.attempts += 1;
        match failure {
            Failure::RetryAt(at) => row.next_attempt_at = at,
            Failure::GiveUp => row.status = Status::Dead,
        }
        Ok(())
    }

    fn requeue_dead(&self, id: OutboxId, at: TimeMs) -> PortResult<()> {
        let mut rows = self.rows.lock().unwrap();
        let row = rows
            .iter_mut()
            .find(|r| r.row.id == id)
            .ok_or_else(not_found)?;
        if row.status != Status::Dead {
            return Err(PortError::conflict("dòng không ở trạng thái dead"));
        }
        row.status = Status::Pending;
        row.next_attempt_at = at;
        Ok(())
    }
}

fn ids(rows: &[OutboxRow]) -> Vec<i64> {
    rows.iter().map(|r| r.id.0).collect()
}

/// lấy theo thứ tự id và tôn trọng `limit`
#[test]
fn returns_due_rows_in_id_order_up_to_the_limit() {
    let queue = InMemoryOutbox::with_pending(5);
    let port: &dyn OutboxQueue = &queue;

    let rows = port.due(TimeMs(100), 3).expect("không lỗi");

    assert_eq!(ids(&rows), vec![1, 2, 3]);
}

/// dòng đã gửi thì không lấy lại
#[test]
fn sent_rows_are_not_due_again() {
    let queue = InMemoryOutbox::with_pending(2);
    queue.mark_sent(OutboxId(1), TimeMs(10)).expect("không lỗi");

    let rows = queue.due(TimeMs(100), 10).expect("không lỗi");

    assert_eq!(ids(&rows), vec![2]);
}

/// dòng lỗi bị lùi lịch không chặn các dòng sau
#[test]
fn a_failed_row_is_postponed_without_blocking_later_rows() {
    let queue = InMemoryOutbox::with_pending(3);
    queue
        .mark_failed(
            OutboxId(1),
            "mất mạng",
            Failure::RetryAt(TimeMs(5_000)),
            TimeMs(100),
        )
        .expect("không lỗi");

    let now = queue.due(TimeMs(100), 10).expect("không lỗi");
    let later = queue.due(TimeMs(5_000), 10).expect("không lỗi");

    assert_eq!(ids(&now), vec![2, 3]);
    assert_eq!(ids(&later), vec![1, 2, 3]);
    assert_eq!(later[0].attempts, 1, "đếm số lần thử");
}

/// bỏ cuộc thì `dead`, không còn đến hạn; người vận hành gửi lại được
#[test]
fn giving_up_makes_the_row_dead_until_an_operator_requeues_it() {
    let queue = InMemoryOutbox::with_pending(1);
    queue
        .mark_failed(OutboxId(1), "cloud từ chối", Failure::GiveUp, TimeMs(100))
        .expect("không lỗi");
    assert_eq!(queue.status_of(OutboxId(1)), Status::Dead);
    assert!(
        queue
            .due(TimeMs(999_999), 10)
            .expect("không lỗi")
            .is_empty()
    );

    queue
        .requeue_dead(OutboxId(1), TimeMs(200))
        .expect("không lỗi");

    assert_eq!(
        ids(&queue.due(TimeMs(200), 10).expect("không lỗi")),
        vec![1]
    );
}

/// đã gửi là trạng thái cuối; chỉ dòng `dead` mới gửi lại được
#[test]
fn sent_is_final_and_only_dead_rows_can_be_requeued() {
    let queue = InMemoryOutbox::with_pending(1);
    queue.mark_sent(OutboxId(1), TimeMs(10)).expect("không lỗi");

    let failed_after_sent = queue
        .mark_failed(OutboxId(1), "x", Failure::GiveUp, TimeMs(20))
        .expect_err("đã gửi rồi");
    let requeue_sent = queue
        .requeue_dead(OutboxId(1), TimeMs(20))
        .expect_err("không phải dead");
    let unknown = queue
        .mark_sent(OutboxId(99), TimeMs(20))
        .expect_err("không có dòng");

    assert_eq!(failed_after_sent.kind(), ErrorKind::Conflict);
    assert_eq!(requeue_sent.kind(), ErrorKind::Conflict);
    assert_eq!(unknown.kind(), ErrorKind::NotFound);
}
