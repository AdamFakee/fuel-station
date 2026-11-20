//! Luồng 7: máy chấm công offline, thử lại.

#[path = "common/harness.rs"]
mod harness;

use harness::Harness;
use station_core::{TerminalId, TimeMs};
use station_ports::party_repo::PartyRepo;
use sync_fsm::{Stage, State};

fn t(id: &str) -> TerminalId {
    TerminalId::new(id)
}

fn pending(h: &Harness) -> usize {
    h.store
        .pending_sync(TimeMs(u64::MAX / 4), 10_000)
        .map_or(usize::MAX, |rows| rows.len())
}

/// một máy tắt thì máy kia vẫn được đẩy; máy tắt được thử lại theo lùi lịch và nhận đủ khi bật lại
#[test]
fn an_offline_terminal_is_retried_with_backoff_and_does_not_block_others() {
    let mut h = Harness::new(2);
    h.devices.admin.set_offline(&t("T1"), true);

    h.step();

    // T2 nhận đủ; T1 chưa nhận gì; cả chu kỳ báo lỗi để lùi lịch.
    assert!(!h.devices.admin.commands_for(&t("T2")).is_empty());
    assert!(h.devices.admin.commands_for(&t("T1")).is_empty());
    assert!(matches!(
        h.service.sync_state(),
        State::Failed {
            stage: Stage::Push,
            attempt: 1,
            ..
        }
    ));
    assert!(pending(&h) > 0, "dòng của T1 vẫn chờ");

    // Chưa tới hạn thử lại (5 giây): bật máy lên cũng chưa gửi.
    h.devices.admin.set_offline(&t("T1"), false);
    h.advance_secs(2);
    h.step();
    assert!(
        h.devices.admin.commands_for(&t("T1")).is_empty(),
        "chưa đến hạn lùi lịch"
    );

    // Đến hạn: T1 nhận đủ, giống T2.
    h.advance_secs(10);
    h.step();
    assert_eq!(
        h.devices.admin.commands_for(&t("T1")),
        h.devices.admin.commands_for(&t("T2"))
    );
    assert_eq!(pending(&h), 0);
    assert!(matches!(h.service.sync_state(), State::Synced { .. }));
}

/// máy tắt lâu: thời gian chờ giữa các lần thử tăng dần (lùi lịch), không dồn dập
#[test]
fn retries_back_off_instead_of_hammering_an_offline_terminal() {
    let mut h = Harness::new(1);
    h.devices.admin.set_offline(&t("T1"), true);
    h.step();

    let mut retry_times = Vec::new();
    for _ in 0..4 {
        if let State::Failed { retry_at, .. } = h.service.sync_state() {
            retry_times.push(retry_at.0);
        }
        h.advance_secs(400); // vượt mọi hạn lùi lịch
        h.step();
    }

    assert!(retry_times.len() >= 3);
    let gaps: Vec<u64> = retry_times.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(
        gaps.iter().all(|g| *g >= 400_000),
        "mỗi lần thử cách nhau theo thời gian tua: {gaps:?}"
    );
    assert!(
        matches!(h.service.sync_state(), State::Failed { attempt, .. } if *attempt >= 3),
        "đếm số lần lỗi tăng dần"
    );
}

/// máy từ chối lệnh (không phải mất kết nối) thì dòng đó thành `dead` ngay: cảnh báo, giữ lại, không thử mãi
#[test]
fn a_terminal_that_rejects_commands_makes_the_rows_dead_instead_of_retrying_forever() {
    let mut h = Harness::new(1);
    h.devices.admin.set_rejecting(&t("T1"), true);

    h.step();

    assert!(h.count("SELECT count(*) FROM terminal_sync WHERE state = 'dead'") > 0);
    assert!(h.devices.admin.commands_for(&t("T1")).is_empty());
}
