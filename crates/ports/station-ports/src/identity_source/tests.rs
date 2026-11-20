//! Unit test của port `IdentitySource`: bản giả phát sẵn một danh sách sự kiện.

use std::collections::VecDeque;

use station_core::{Method, PortError};

use super::*;

/// Phát các kết quả đã xếp sẵn; hết thì trả `Ok(None)` như khi hết `timeout`.
struct ScriptedSource {
    script: VecDeque<PortResult<Option<IdentityEvent>>>,
}

impl IdentitySource for ScriptedSource {
    fn next_event(&mut self, _timeout: DurationMs) -> PortResult<Option<IdentityEvent>> {
        self.script.pop_front().unwrap_or(Ok(None))
    }
}

fn event(card: &str, at: u64) -> IdentityEvent {
    IdentityEvent {
        terminal: TerminalId::new("T1"),
        credential: Credential {
            method: Method::Card,
            external_id: card.to_string(),
        },
        received_at: TimeMs(at),
        terminal_serial: Some(at),
        terminal_time: None,
    }
}

/// sự kiện đến theo thứ tự, hết thì `Ok(None)` (không phải lỗi)
#[test]
fn yields_events_in_order_then_none_on_timeout() {
    let mut source = ScriptedSource {
        script: VecDeque::from([Ok(Some(event("A", 1))), Ok(Some(event("B", 2)))]),
    };
    let source: &mut dyn IdentitySource = &mut source;

    let first = source.next_event(DurationMs(1_000)).expect("không lỗi");
    let second = source.next_event(DurationMs(1_000)).expect("không lỗi");
    let third = source.next_event(DurationMs(1_000)).expect("không lỗi");

    assert_eq!(first, Some(event("A", 1)));
    assert_eq!(second, Some(event("B", 2)));
    assert_eq!(third, None);
}

/// mất kết nối là lỗi thử lại được; gọi tiếp vẫn nhận được sự kiện sau đó
#[test]
fn connection_loss_is_a_retryable_error_and_the_stream_continues() {
    let mut source = ScriptedSource {
        script: VecDeque::from([
            Err(PortError::unavailable("mất kết nối alertStream")),
            Ok(Some(event("A", 5))),
        ]),
    };

    let error = source.next_event(DurationMs(1_000)).expect_err("lỗi");
    let after = source.next_event(DurationMs(1_000)).expect("không lỗi");

    assert!(error.is_retryable());
    assert_eq!(after, Some(event("A", 5)));
}
