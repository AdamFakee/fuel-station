//! Unit test của port `Announcer`: bản giả ghi lại những gì đã phát.

use std::sync::Mutex;

use station_core::PortError;

use super::*;

/// Ghi lại thông báo; `offline` thì phát không được.
struct RecordingAnnouncer {
    played: Mutex<Vec<(PumpId, Prompt)>>,
    offline: bool,
}

impl Announcer for RecordingAnnouncer {
    fn announce(&self, pump: PumpId, prompt: Prompt) -> PortResult<()> {
        if self.offline {
            return Err(PortError::unavailable("máy chấm công tắt"));
        }
        self.played.lock().unwrap().push((pump, prompt));
        Ok(())
    }
}

/// phát đúng thông báo tại đúng trụ
#[test]
fn plays_the_prompt_at_the_given_pump() {
    let announcer = RecordingAnnouncer {
        played: Mutex::new(Vec::new()),
        offline: false,
    };
    let port: &dyn Announcer = &announcer;

    port.announce(PumpId(1), Prompt::Ready).expect("không lỗi");
    port.announce(PumpId(2), Prompt::Rejected(RejectReason::Expired))
        .expect("không lỗi");

    assert_eq!(
        *announcer.played.lock().unwrap(),
        vec![
            (PumpId(1), Prompt::Ready),
            (PumpId(2), Prompt::Rejected(RejectReason::Expired)),
        ]
    );
}

/// lỗi phát chỉ là một `Err` để ghi log: người gọi bỏ qua được, việc khác vẫn chạy tiếp
#[test]
fn announce_failure_can_be_ignored_by_the_caller() {
    let announcer = RecordingAnnouncer {
        played: Mutex::new(Vec::new()),
        offline: true,
    };

    let result = announcer.announce(PumpId(1), Prompt::Error);

    assert!(result.is_err());
    assert!(announcer.played.lock().unwrap().is_empty());
}
