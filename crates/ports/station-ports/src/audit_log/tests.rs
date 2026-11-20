//! Unit test của port `AuditLog`: bản giả chỉ thêm và loại trùng theo (máy, số thứ tự sự kiện).

use std::sync::Mutex;

use station_core::Method;

use super::*;

/// Nhật ký giả: giữ các dòng đã ghi.
struct RecordingAuditLog {
    entries: Mutex<Vec<AuditEntry>>,
}

impl AuditLog for RecordingAuditLog {
    fn append(&self, entry: &AuditEntry) -> PortResult<AppendOutcome> {
        let mut entries = self.entries.lock().unwrap();
        let same_event = |old: &AuditEntry| match (&old.terminal, &entry.terminal) {
            (Some(a), Some(b)) => {
                old.kind == AuditKind::Credential
                    && entry.kind == AuditKind::Credential
                    && a.serial.is_some()
                    && a.terminal == b.terminal
                    && a.serial == b.serial
            }
            (Some(_) | None, Some(_) | None) => false,
        };
        if entries.iter().any(same_event) {
            return Ok(AppendOutcome::Duplicate);
        }
        entries.push(entry.clone());
        Ok(AppendOutcome::Appended)
    }
}

fn credential_entry(serial: u64) -> AuditEntry {
    let mut entry = AuditEntry::new(TimeMs(1_000), AuditKind::Credential);
    entry.terminal = Some(TerminalStamp {
        terminal: TerminalId::new("T1"),
        serial: Some(serial),
        time: None,
    });
    entry.credential = Some(Credential {
        method: Method::Card,
        external_id: "0001".to_string(),
    });
    entry.decision = Some(AuditDecision::Reject);
    entry.reason = Some(RejectReason::Unknown);
    entry
}

/// dòng mới chỉ có thời điểm và loại
#[test]
fn new_entry_has_only_time_and_kind() {
    let entry = AuditEntry::new(TimeMs(5), AuditKind::PairFormed);

    assert_eq!(entry.at, TimeMs(5));
    assert_eq!(entry.kind, AuditKind::PairFormed);
    assert!(entry.pump.is_none() && entry.credential.is_none() && entry.party.is_none());
    assert!(entry.decision.is_none() && entry.reason.is_none() && entry.detail.is_none());
}

/// cùng một sự kiện của máy (alertStream và truy vấn bù) chỉ ghi một lần
#[test]
fn the_same_terminal_event_is_appended_only_once() {
    let log = RecordingAuditLog {
        entries: Mutex::new(Vec::new()),
    };
    let port: &dyn AuditLog = &log;

    let first = port.append(&credential_entry(42)).expect("không lỗi");
    let again = port.append(&credential_entry(42)).expect("không lỗi");
    let other = port.append(&credential_entry(43)).expect("không lỗi");

    assert_eq!(first, AppendOutcome::Appended);
    assert_eq!(again, AppendOutcome::Duplicate);
    assert_eq!(other, AppendOutcome::Appended);
    assert_eq!(log.entries.lock().unwrap().len(), 2);
}

/// các dòng không có số thứ tự sự kiện (ghép cặp, mở khóa) luôn được ghi
#[test]
fn entries_without_a_terminal_serial_are_never_deduplicated() {
    let log = RecordingAuditLog {
        entries: Mutex::new(Vec::new()),
    };
    let entry = AuditEntry::new(TimeMs(1), AuditKind::UnlockRequested);

    let first = log.append(&entry).expect("không lỗi");
    let second = log.append(&entry).expect("không lỗi");

    assert_eq!(first, AppendOutcome::Appended);
    assert_eq!(second, AppendOutcome::Appended);
    assert_eq!(log.entries.lock().unwrap().len(), 2);
}
