//! Unit test của port `MasterDataSource`: bản giả phát thay đổi theo từng lô, cursor là chỉ số trong danh sách.

use station_core::{PartyKind, PartyStatus, PortError};

use super::*;

/// Server giả: có sẵn danh sách thay đổi, trả mỗi lô `page_size` thay đổi. Cursor là vị trí đã kéo tới.
struct FakeMasterData {
    changes: Vec<Change>,
    page_size: usize,
    offline: bool,
}

impl MasterDataSource for FakeMasterData {
    fn pull(&self, since: Option<&Cursor>) -> PortResult<PullBatch> {
        if self.offline {
            return Err(PortError::unavailable("chưa có mạng"));
        }
        let start = match since {
            None => 0,
            Some(Cursor(text)) => text
                .parse::<usize>()
                .map_err(|_| PortError::invalid_data("cursor không hợp lệ"))?,
        };
        let end = (start + self.page_size).min(self.changes.len());
        Ok(PullBatch {
            changes: self.changes[start..end].to_vec(),
            next_cursor: Cursor(end.to_string()),
            has_more: end < self.changes.len(),
        })
    }
}

fn party_change(id: i64) -> Change {
    Change::Party(PartyRecord {
        person: Person {
            id: PartyId(id),
            kind: PartyKind::Driver,
            code: format!("d{id}"),
            name: format!("Tài xế {id}"),
            status: PartyStatus::Active,
            valid_from: None,
            valid_to: None,
            allowed_here: true,
        },
        plate: None,
        cloud_id: format!("c{id}"),
        version: 1,
    })
}

fn terminal_record() -> TerminalRecord {
    TerminalRecord {
        id: TerminalId::new("T1"),
        pump_id: PumpId(1),
        host: "192.168.1.1".to_string(),
        port: 80,
        https: false,
        username: "admin".to_string(),
        password: Secret::new("mat-khau-that"),
        cloud_id: "t1".to_string(),
        version: 1,
    }
}

/// kéo từng lô đến khi hết (`has_more = false`), mỗi lần dùng cursor của lô trước
#[test]
fn pulls_in_batches_following_the_cursor_until_no_more() {
    let source = FakeMasterData {
        changes: (1..=5).map(party_change).collect(),
        page_size: 2,
        offline: false,
    };
    let port: &dyn MasterDataSource = &source;

    let mut cursor: Option<Cursor> = None;
    let mut pulled = 0;
    let mut batches = 0;
    loop {
        let batch = port.pull(cursor.as_ref()).expect("không lỗi");
        pulled += batch.changes.len();
        batches += 1;
        cursor = Some(batch.next_cursor);
        if !batch.has_more {
            break;
        }
    }

    assert_eq!((pulled, batches), (5, 3));
}

/// kéo lại cùng cursor cho cùng kết quả (không có tác dụng phụ)
#[test]
fn pulling_the_same_cursor_again_gives_the_same_batch() {
    let source = FakeMasterData {
        changes: (1..=3).map(party_change).collect(),
        page_size: 2,
        offline: false,
    };
    let cursor = Cursor("1".to_string());

    let first = source.pull(Some(&cursor)).expect("không lỗi");
    let second = source.pull(Some(&cursor)).expect("không lỗi");

    assert_eq!(first, second);
}

/// chưa có mạng (lần chạy đầu) là lỗi thử lại được, không phải lỗi nghiêm trọng
#[test]
fn no_network_is_a_retryable_error() {
    let source = FakeMasterData {
        changes: Vec::new(),
        page_size: 10,
        offline: true,
    };

    let error = source.pull(None).expect_err("chưa có mạng");

    assert!(error.is_retryable());
}

/// `Debug` của cấu hình máy chấm công không lộ mật khẩu, kể cả khi in cả `Change`
#[test]
fn debug_output_of_a_terminal_change_never_shows_the_password() {
    let change = Change::Terminal(terminal_record());

    let text = format!("{change:?}");

    assert!(
        !text.contains("mat-khau-that"),
        "mật khẩu lọt ra Debug: {text}"
    );
    assert!(text.contains("Secret(***)"));
}
