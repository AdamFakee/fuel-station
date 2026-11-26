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
        | TerminalCommand::DeleteAllCards { employee_no }
        | TerminalCommand::UpsertFace { employee_no, .. }
        | TerminalCommand::DeleteFace { employee_no } => Some(employee_no),
        TerminalCommand::DeleteCard { .. } => None,
    }
}

/// kéo từ server, lưu cục bộ, rồi đẩy xuống MỌI máy chấm công: mỗi người một chuỗi lệnh (người trước, rồi thẻ và mặt); xong thì không còn việc tồn
#[test]
fn server_changes_are_pulled_stored_and_pushed_to_every_terminal_person_by_person() {
    let mut h = Harness::new(2);

    h.step();

    // 3 người hợp lệ (xe, xe hết hạn, tài xế) được đẩy; người bị cấm thì chỉ nhận lệnh xóa (đảm bảo máy không có họ), không bao giờ được thêm.
    let t1 = h.devices.admin.commands_for(&t("T1"));
    assert_eq!(t1.iter().filter(|c| is_person(c)).count(), 3);
    for blocked in t1.iter().filter(|c| employee_of(c) == Some("BLK0001")) {
        assert!(
            matches!(blocked, TerminalCommand::DeletePerson { .. }),
            "người bị cấm không được thêm xuống máy: {blocked:?}"
        );
    }
    // Mỗi người là một khối liền nhau, bắt đầu bằng UpsertPerson: không có thẻ hay mặt nào đứng trước người của nó.
    let mut seen = std::collections::HashSet::new();
    for command in &t1 {
        let employee = employee_of(command).expect("mọi lệnh đồng bộ có mã nhân viên");
        if is_person(command) || matches!(command, TerminalCommand::DeletePerson { .. }) {
            assert!(seen.insert(employee.to_string()), "mỗi người một khối");
        } else {
            assert!(
                seen.contains(employee),
                "thẻ hoặc mặt của {employee} đứng trước người của nó: {t1:?}"
            );
        }
    }
    assert!(t1.iter().any(
        |c| matches!(c, TerminalCommand::UpsertFace { employee_no, .. } if employee_no == "DRV0001")
    ));

    // Máy giả có đúng những người hợp lệ, thẻ và mặt đúng chủ; người bị cấm không có trên máy.
    let device = h.devices.admin.device(&t("T1"));
    let people: Vec<&str> = device.people.keys().map(String::as_str).collect();
    assert_eq!(people, vec!["DRV0001", "EXP0001", "VEH0001"]);
    assert_eq!(device.cards_of("DRV0001"), vec!["DCARD0001".to_string()]);
    assert!(device.faces.contains_key("DRV0001"));
    assert!(!device.cards.contains_key("BLKCARD"));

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

/// số dòng đồng bộ chưa xong (xuống mọi máy) của người có mã nhân viên `code`
fn unsynced(h: &Harness, code: &str) -> i64 {
    h.count(&format!(
        "SELECT count(*) FROM terminal_sync s JOIN party p ON p.id = s.ref_id WHERE p.code = '{code}' AND s.state <> 'synced'"
    ))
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

/// thay đổi mới trên server: chu kỳ kế tiếp kéo về và chỉ đẩy NGƯỜI bị ảnh hưởng (cả chuỗi lệnh của người đó), không đụng người khác
#[test]
fn a_later_server_change_pushes_only_the_affected_person() {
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

    let commands = h.devices.admin.commands_for(&t("T1"));
    assert!(
        commands.iter().all(|c| employee_of(c) == Some("DRV0001")),
        "chỉ người có thẻ mới được đẩy lại: {commands:?}"
    );
    assert!(commands.contains(&TerminalCommand::UpsertCard {
        employee_no: "DRV0001".to_string(),
        card_no: "DCARD-SPARE".to_string()
    }));
    let device = h.devices.admin.device(&t("T1"));
    assert_eq!(
        device.cards_of("DRV0001"),
        vec!["DCARD-SPARE".to_string(), "DCARD0001".to_string()],
        "thẻ cũ vẫn còn sau khi người được đặt lại"
    );
    assert!(device.faces.contains_key("DRV0001"), "mặt vẫn còn");
}

/// server chỉ tăng phiên bản của người (không đổi gì máy cần biết): dấu vân tay giống nhau nên không gửi lệnh nào xuống máy
#[test]
fn a_version_bump_that_changes_nothing_the_terminal_cares_about_sends_nothing() {
    let mut h = Harness::new(1);
    h.step();
    h.devices.admin.clear();

    h.master
        .publish(vec![station_ports::master_data_source::Change::Party(
            station_ports::master_data_source::PartyRecord {
                cloud_id: "party-1001".to_string(),
                person: station_core::Person {
                    id: station_core::PartyId(1001),
                    kind: PartyKind::Driver,
                    code: "DRV0001".to_string(),
                    name: "Tuấn".to_string(),
                    status: PartyStatus::Active,
                    valid_from: None,
                    valid_to: None,
                },
                plate: None,
                version: 2,
            },
        )]);
    h.advance_secs(61);
    h.step();

    assert!(h.devices.admin.received().is_empty());
    assert!(
        h.store
            .pending_sync(TimeMs(u64::MAX / 4), 10_000)
            .expect("đọc")
            .is_empty(),
        "dòng được đánh dấu xong mà không gọi máy"
    );
}

/// người có khuôn mặt chưa có ảnh: chưa đẩy được nên giữ chờ (không gửi lệnh nào cho người đó), nhưng không chặn người khác; ảnh về thì đẩy
#[test]
fn a_person_whose_face_has_no_image_yet_waits_without_blocking_others() {
    let mut h = Harness::new(1);
    h.step();
    h.devices.admin.clear();

    // Tài xế mới 1003 có mặt nhưng chưa có ảnh; tài xế 1004 đầy đủ.
    h.master.publish(vec![
        harness::party(harness::person(
            1003,
            PartyKind::Driver,
            "DRV0003",
            "Chờ ảnh",
            PartyStatus::Active,
            None,
        )),
        harness::credential(
            30_003,
            1003,
            station_core::Method::Face,
            "DRV0003",
            station_core::CredentialStatus::Active,
            1,
        ),
        harness::party(harness::person(
            1004,
            PartyKind::Driver,
            "DRV0004",
            "Đủ",
            PartyStatus::Active,
            None,
        )),
    ]);
    h.advance_secs(61);
    h.step();

    let commands = h.devices.admin.commands_for(&t("T1"));
    assert!(
        commands.iter().all(|c| employee_of(c) != Some("DRV0003")),
        "chưa gửi gì cho người chờ ảnh: {commands:?}"
    );
    assert!(
        h.devices
            .admin
            .device(&t("T1"))
            .people
            .contains_key("DRV0004")
    );
    assert_eq!(
        unsynced(&h, "DRV0003"),
        1,
        "người chờ ảnh vẫn pending, không bị đánh xong"
    );

    // Ảnh về: người đó được đẩy đủ.
    h.master
        .publish(vec![station_ports::master_data_source::Change::Face(
            station_ports::master_data_source::FaceRecord {
                credential_id: station_core::CredentialId(30_003),
                source: station_ports::master_data_source::FaceSource::Url(
                    "http://mock.local/faces/DRV0003.jpg".to_string(),
                ),
                version: 1,
            },
        )]);
    h.advance_secs(61);
    h.step();

    assert!(
        h.devices
            .admin
            .device(&t("T1"))
            .faces
            .contains_key("DRV0003")
    );
    assert_eq!(unsynced(&h, "DRV0003"), 0);
}
