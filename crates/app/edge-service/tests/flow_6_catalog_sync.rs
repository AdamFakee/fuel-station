//! Luồng 6: đồng bộ từ cloud về máy chấm công.

#[path = "common/harness.rs"]
mod harness;

use harness::Harness;
use station_core::{PartyKind, PartyStatus, TerminalId, TimeMs};
use station_ports::party_repo::PartyRepo;
use station_ports::terminal_admin::TerminalCommand;

fn t(id: &str) -> TerminalId {
    TerminalId::new(id)
}

fn is_person(command: &TerminalCommand) -> bool {
    matches!(command, TerminalCommand::UpsertPerson { .. })
}

fn employee_of(command: &TerminalCommand) -> Option<&str> {
    match command {
        TerminalCommand::UpsertPerson { employee_no, .. }
        | TerminalCommand::DeletePerson { employee_no }
        | TerminalCommand::UpsertCard { employee_no, .. }
        | TerminalCommand::UpsertFace { employee_no, .. }
        | TerminalCommand::DeleteFace { employee_no } => Some(employee_no),
        TerminalCommand::DeleteCard { .. } => None,
    }
}

/// kéo từ server, lưu cục bộ, rồi đẩy xuống MỌI máy chấm công: thêm người trước, rồi thẻ và mặt; xong thì không còn việc tồn
#[test]
fn server_changes_are_pulled_stored_and_pushed_to_every_terminal_in_order() {
    let mut h = Harness::new(2);

    h.step();

    // 3 người hợp lệ (xe, xe hết hạn, tài xế) được đẩy; người bị cấm thì không (và thẻ của họ cũng không).
    let t1 = h.devices.admin.commands_for(&t("T1"));
    let people = t1.iter().filter(|c| is_person(c)).count();
    assert_eq!(people, 3);
    let first_non_person = t1
        .iter()
        .position(|c| !is_person(c))
        .expect("có thẻ và mặt");
    assert_eq!(
        first_non_person, people,
        "mọi UpsertPerson đứng trước thẻ và mặt"
    );
    assert!(t1.iter().any(
        |c| matches!(c, TerminalCommand::UpsertFace { employee_no, .. } if employee_no == "DRV0001")
    ));
    assert!(
        t1.iter().all(|c| employee_of(c) != Some("BLK0001")),
        "người bị cấm không được đẩy xuống máy"
    );

    // Hai máy nhận đúng như nhau (tài xế và xe không gắn với trụ).
    assert_eq!(t1, h.devices.admin.commands_for(&t("T2")));

    // Không còn dòng đồng bộ tồn; máy đồng bộ ở trạng thái xong.
    assert!(
        h.store
            .pending_sync(TimeMs(u64::MAX / 4), 10_000)
            .expect("đọc")
            .is_empty()
    );
    assert!(matches!(
        h.service.sync_state(),
        sync_fsm::State::Synced { .. }
    ));
}

/// dữ liệu cục bộ là nguồn sự thật: người và credential đã được ghi vào DB, đúng loại và trạng thái
#[test]
fn pulled_data_lands_in_the_local_database() {
    let mut h = Harness::new(1);

    h.step();

    assert_eq!(h.count("SELECT count(*) FROM party"), 4);
    assert_eq!(h.count("SELECT count(*) FROM credential"), 5);
    assert_eq!(h.count("SELECT count(*) FROM face_image"), 1);
    assert_eq!(
        h.strings("SELECT status FROM party WHERE code = 'BLK0001'"),
        vec!["blocked"]
    );
    assert_eq!(h.count("SELECT count(*) FROM pump"), 1);
    assert_eq!(h.strings("SELECT com_port FROM sensor"), vec!["COM1"]);
    let _ = (PartyKind::Driver, PartyStatus::Active);
}

/// không có thay đổi mới thì chu kỳ sau không gửi lại gì xuống máy
#[test]
fn a_cycle_with_nothing_new_sends_nothing() {
    let mut h = Harness::new(1);
    h.step();
    h.devices.admin.clear();

    h.advance_secs(61);
    h.step();

    assert!(h.devices.admin.received().is_empty());
}

/// thay đổi mới trên server: chu kỳ kế tiếp kéo về và chỉ đẩy phần thay đổi
#[test]
fn a_later_server_change_is_pushed_incrementally() {
    let mut h = Harness::new(1);
    h.step();
    h.devices.admin.clear();

    h.master.publish(vec![harness::credential(
        20_009,
        1001,
        station_core::Method::Card,
        "DCARD-SPARE",
        station_core::CredentialStatus::Active,
        1,
    )]);
    h.advance_secs(61);
    h.step();

    assert_eq!(
        h.devices.admin.commands_for(&t("T1")),
        vec![TerminalCommand::UpsertCard {
            employee_no: "DRV0001".to_string(),
            card_no: "DCARD-SPARE".to_string()
        }]
    );
}
