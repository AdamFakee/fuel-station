//! Unit test của port `CloudSink`: bản giả loại trùng theo `id` và mô phỏng các kiểu lỗi mà relay phải phân biệt.

use std::collections::HashSet;
use std::sync::Mutex;

use station_core::{ErrorKind, PortError};

use super::*;

/// Cloud giả: nhận được thì nhớ `id`; gửi lại cùng `id` vẫn thành công (loại trùng).
struct FakeCloudSink {
    received: Mutex<HashSet<String>>,
    mode: Mode,
}

#[derive(Clone, Copy)]
enum Mode {
    Healthy,
    Offline,
    RejectsEverything,
}

impl CloudSink for FakeCloudSink {
    fn publish(&self, envelope: &Envelope) -> PortResult<()> {
        match self.mode {
            Mode::Offline => Err(PortError::unavailable("không có mạng")),
            Mode::RejectsEverything => Err(PortError::rejected("định dạng sai")),
            Mode::Healthy => {
                self.received.lock().unwrap().insert(envelope.id.clone());
                Ok(())
            }
        }
    }
}

fn envelope(id: &str) -> Envelope {
    Envelope {
        id: id.to_string(),
        topic: "sale.completed".to_string(),
        version: 1,
        occurred_at: TimeMs(1_000),
        payload: "{}".to_string(),
    }
}

fn sink(mode: Mode) -> FakeCloudSink {
    FakeCloudSink {
        received: Mutex::new(HashSet::new()),
        mode,
    }
}

/// gửi lại cùng `id` không hại và không tạo bản sao
#[test]
fn publishing_the_same_id_twice_is_harmless() {
    let cloud = sink(Mode::Healthy);
    let port: &dyn CloudSink = &cloud;

    port.publish(&envelope("sale:1234:49")).expect("không lỗi");
    port.publish(&envelope("sale:1234:49")).expect("không lỗi");

    assert_eq!(cloud.received.lock().unwrap().len(), 1);
}

/// mất mạng là lỗi thử lại được; bị từ chối thì thử lại cũng vô ích: relay dựa vào đây để chọn lùi lịch hay `dead`
#[test]
fn offline_is_retryable_but_rejection_is_not() {
    let offline = sink(Mode::Offline)
        .publish(&envelope("a"))
        .expect_err("mất mạng");
    let rejected = sink(Mode::RejectsEverything)
        .publish(&envelope("a"))
        .expect_err("bị từ chối");

    assert!(offline.is_retryable());
    assert_eq!(rejected.kind(), ErrorKind::Rejected);
    assert!(!rejected.is_retryable());
}
