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

/// máy từ chối tài khoản (sai mật khẩu hoặc đang khóa): chỉ gọi ĐÚNG MỘT LẦN rồi dừng cả máy, không đánh `dead` dòng nào,
/// không gọi lại trong thời gian chờ; máy khác vẫn được đẩy
#[test]
fn a_terminal_that_refuses_the_account_is_called_once_and_nothing_is_marked_dead() {
    let mut h = Harness::new(2);
    h.devices.admin.set_unauthorized(&t("T1"), true);

    h.step();

    assert_eq!(
        h.devices.admin.attempts_for(&t("T1")),
        1,
        "một lần sai tài khoản là dừng, không gửi tiếp từng lệnh"
    );
    assert_eq!(
        h.count("SELECT count(*) FROM terminal_sync WHERE state = 'dead'"),
        0
    );
    assert!(pending(&h) > 0, "dòng của T1 vẫn chờ");
    assert!(
        !h.devices.admin.commands_for(&t("T2")).is_empty(),
        "máy khác vẫn được đẩy"
    );
    assert!(
        matches!(h.service.sync_state(), State::Synced { .. }),
        "không tính là lỗi của chu kỳ (không lùi lịch, không đi tới Dead)"
    );

    // Nhiều chu kỳ sau, vẫn trong thời gian chờ: không gọi thêm lần nào.
    for _ in 0..5 {
        h.advance_secs(61);
        h.step();
    }
    assert_eq!(h.devices.admin.attempts_for(&t("T1")), 1);
}

/// hết thời gian chờ hoặc người vận hành bấm đồng bộ ngay (sau khi sửa mật khẩu) thì máy được thử lại và nhận đủ
#[test]
fn the_terminal_is_retried_after_the_cooldown_or_a_manual_sync() {
    let mut h = Harness::new(1);
    h.devices.admin.set_unauthorized(&t("T1"), true);
    h.step();
    assert_eq!(h.devices.admin.attempts_for(&t("T1")), 1);

    // Sửa mật khẩu rồi bấm đồng bộ ngay: thử lại ngay dù chưa hết thời gian chờ.
    h.devices.admin.set_unauthorized(&t("T1"), false);
    h.service.sync_now();

    assert!(!h.devices.admin.commands_for(&t("T1")).is_empty());
    assert_eq!(pending(&h), 0);
}

/// hết thời gian chờ thì tự thử lại một lần (không cần ai bấm)
#[test]
fn the_terminal_is_retried_on_its_own_once_the_cooldown_has_passed() {
    let mut h = Harness::new(1);
    h.devices.admin.set_unauthorized(&t("T1"), true);
    h.step();
    h.devices.admin.set_unauthorized(&t("T1"), false);

    h.advance_secs(29 * 60);
    h.step();
    assert!(
        h.devices.admin.commands_for(&t("T1")).is_empty(),
        "chưa hết thời gian chờ"
    );

    h.advance_secs(2 * 60);
    h.step();
    assert!(!h.devices.admin.commands_for(&t("T1")).is_empty());
    assert_eq!(pending(&h), 0);
}

/// máy tắt GIỮA chuỗi lệnh của một người (đã xóa hết thẻ, chưa kịp thêm thẻ mới) rồi danh mục quay về đúng trạng thái đã đẩy trước đó:
/// vẫn phải đẩy lại (dấu vân tay cũ đã bị bỏ trước khi gửi lệnh đầu), không thì máy mất thẻ vì tưởng "đã đúng"
#[test]
fn an_interrupted_push_is_redone_even_when_the_person_returns_to_the_previously_pushed_state() {
    use station_core::{CredentialStatus, Method};

    let mut h = Harness::new(1);
    h.step();
    assert_eq!(
        h.devices.admin.device(&t("T1")).cards_of("DRV0001"),
        vec!["DCARD0001".to_string()]
    );

    // Đổi thẻ trên server, nhưng máy tắt sau hai lệnh (UpsertPerson, DeleteAllCards): máy đang không có thẻ nào.
    h.devices.admin.set_offline_after(&t("T1"), 2);
    h.master.publish(vec![
        harness::credential(
            20_001,
            1001,
            Method::Card,
            "DCARD0001",
            CredentialStatus::Revoked,
            2,
        ),
        harness::credential(
            20_099,
            1001,
            Method::Card,
            "DCARD-NEW",
            CredentialStatus::Active,
            1,
        ),
    ]);
    h.advance_secs(61);
    h.step();
    assert!(
        h.devices
            .admin
            .device(&t("T1"))
            .cards_of("DRV0001")
            .is_empty()
    );

    // Server hoàn tác: thẻ cũ đang hoạt động trở lại, thẻ mới thu hồi. Trạng thái mong muốn giống hệt lần đẩy thành công trước.
    h.master.publish(vec![
        harness::credential(
            20_099,
            1001,
            Method::Card,
            "DCARD-NEW",
            CredentialStatus::Revoked,
            2,
        ),
        harness::credential(
            20_100,
            1001,
            Method::Card,
            "DCARD0001",
            CredentialStatus::Active,
            1,
        ),
    ]);
    // Người vận hành bấm đồng bộ ngay (máy vẫn tắt): kéo được bản hoàn tác nhưng chưa đẩy được.
    h.service.sync_now();
    h.devices.admin.set_offline(&t("T1"), false);
    h.advance_secs(400);
    h.step();

    assert_eq!(
        h.devices.admin.device(&t("T1")).cards_of("DRV0001"),
        vec!["DCARD0001".to_string()],
        "thẻ phải được đẩy lại"
    );
    assert_eq!(pending(&h), 0);
}
