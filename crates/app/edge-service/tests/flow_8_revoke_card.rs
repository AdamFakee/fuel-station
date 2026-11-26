//! Luồng 8: thu hồi thẻ có hiệu lực ngay; và máy chấm công luôn khớp danh mục sau mỗi thay đổi (đồng bộ theo từng người).
//!
//! Máy giả (`FakeTerminalAdmin::device`) giữ trạng thái như máy thật (thẻ khóa theo số thẻ, mặt khóa theo mã nhân viên),
//! nên các test ở đây kiểm KẾT QUẢ trên máy chứ không kiểm từng lệnh.

#[path = "common/harness.rs"]
mod harness;

use harness::{Harness, driver_card};
use station_core::{
    CredentialStatus, Method, PartyKind, PartyStatus, PumpId, RejectReason, TerminalId,
};
use station_ports::announcer::Prompt;
use station_ports::master_data_source::{Change, FaceRecord, FaceSource};
use station_ports::terminal_admin::{TerminalAdmin, TerminalCommand};

fn t1() -> TerminalId {
    TerminalId::new("T1")
}

fn revoke_driver_card() -> Vec<Change> {
    vec![harness::credential(
        20_001,
        1001,
        Method::Card,
        "DCARD0001",
        CredentialStatus::Revoked,
        2,
    )]
}

/// thu hồi thẻ: ngay khi dữ liệu về, quẹt lại bị từ chối `Blocked`, và thẻ biến mất khỏi máy chấm công (người vẫn còn)
#[test]
fn a_revoked_card_is_rejected_at_once_and_removed_from_the_terminals() {
    let mut h = Harness::new(1);
    h.step();
    h.present(1, driver_card());
    h.step();
    assert_eq!(
        h.audit(),
        vec!["credential:accept:"],
        "trước khi thu hồi: hợp lệ"
    );
    assert_eq!(
        h.devices.admin.device(&t1()).cards_of("DRV0001"),
        vec!["DCARD0001".to_string()]
    );

    h.master.publish(revoke_driver_card());
    h.advance_secs(61);
    h.step();
    h.present(1, driver_card());
    h.step();

    assert_eq!(
        h.audit().last().map(String::as_str),
        Some("credential:reject:Blocked")
    );
    assert_eq!(
        h.devices.announcer.prompts_for(PumpId(1)).last(),
        Some(&Prompt::Rejected(RejectReason::Blocked))
    );
    let device = h.devices.admin.device(&t1());
    assert!(
        device.cards_of("DRV0001").is_empty(),
        "thẻ đã thu hồi phải biến mất khỏi máy"
    );
    assert!(
        device.people.contains_key("DRV0001"),
        "thu hồi thẻ không xóa người"
    );
    assert!(
        device.faces.contains_key("DRV0001"),
        "mặt của người đó vẫn còn"
    );
}

/// máy chấm công offline lúc thu hồi: thẻ VẪN bị từ chối ngay (dữ liệu cục bộ là nguồn sự thật), việc xóa trên máy làm sau
#[test]
fn revocation_is_effective_even_while_the_terminal_is_offline() {
    let mut h = Harness::new(1);
    h.step();
    h.devices.admin.set_offline(&t1(), true);
    h.devices.admin.clear(); // chỉ xét những gì máy nhận từ lúc này

    h.master.publish(revoke_driver_card());
    h.advance_secs(61);
    h.step();
    // Máy vẫn "nhớ" thẻ, nên vẫn báo hợp lệ; nhưng hệ thống tra danh mục cục bộ.
    h.present(1, driver_card());
    h.step();

    assert_eq!(
        h.audit().last().map(String::as_str),
        Some("credential:reject:Blocked")
    );
    assert!(
        h.devices.admin.commands_for(&t1()).is_empty(),
        "máy offline: chưa xóa được"
    );
    assert_eq!(
        h.devices.admin.device(&t1()).cards_of("DRV0001"),
        vec!["DCARD0001".to_string()],
        "máy offline vẫn giữ thẻ cũ"
    );

    // Máy bật lại, đến hạn thử: thẻ được xóa.
    h.devices.admin.set_offline(&t1(), false);
    h.advance_secs(30);
    h.step();
    assert!(h.devices.admin.device(&t1()).cards_of("DRV0001").is_empty());
}

/// sau khi thu hồi, vẫn quẹt thẻ khác của cùng tài xế (mặt) được
#[test]
fn the_driver_can_still_use_another_credential_after_a_card_is_revoked() {
    let mut h = Harness::new(1);
    h.step();
    h.master.publish(revoke_driver_card());
    h.advance_secs(61);
    h.step();

    h.present(1, harness::driver_face());
    h.step();

    assert_eq!(
        h.audit().last().map(String::as_str),
        Some("credential:accept:")
    );
}

/// ảnh mặt bị thu hồi mà DB chưa từng ghi nhận đẩy (ví dụ DB mới sau khi cài lại, ảnh đã lên máy từ trước): máy vẫn bị xóa mặt đó
#[test]
fn a_revoked_face_the_db_never_pushed_is_still_deleted_from_the_terminals() {
    let mut h = Harness::new(1);
    h.step();
    // Máy đã có tài xế 1003 và ảnh mặt từ trước (đẩy tay hoặc từ DB cũ); DB này chưa từng biết.
    let admin: &dyn TerminalAdmin = &h.devices.admin;
    admin
        .apply(
            &t1(),
            &TerminalCommand::UpsertPerson {
                employee_no: "DRV0003".to_string(),
                name: "Tài xế mới".to_string(),
                valid_from: None,
                valid_to: None,
            },
        )
        .expect("máy có người từ trước");
    admin
        .apply(
            &t1(),
            &TerminalCommand::UpsertFace {
                employee_no: "DRV0003".to_string(),
                image: FaceSource::Url("http://old/face.jpg".to_string()),
            },
        )
        .expect("máy có mặt từ trước");

    // Tài xế 1003 về từ server cùng mặt 20_050 đã thu hồi (người này không có mặt nào đang hoạt động).
    h.master.publish(vec![
        harness::party(harness::person(
            1003,
            PartyKind::Driver,
            "DRV0003",
            "Tài xế mới",
            PartyStatus::Active,
            None,
        )),
        harness::credential(
            20_050,
            1003,
            Method::Face,
            "DRV0003",
            CredentialStatus::Revoked,
            2,
        ),
    ]);
    h.advance_secs(61);
    h.step();

    let device = h.devices.admin.device(&t1());
    assert!(
        device.people.contains_key("DRV0003"),
        "người hoạt động vẫn có trên máy"
    );
    assert!(
        !device.faces.contains_key("DRV0003"),
        "mặt cũ trên máy phải bị xóa dù DB chưa từng đẩy ảnh này"
    );
}

/// gỡ ảnh trên admin (chỉ thu hồi, người không còn mặt nào đang hoạt động): máy nhận lệnh xóa mặt và không còn mặt
#[test]
fn removing_the_only_face_deletes_it_from_the_terminals() {
    let mut h = Harness::new(1);
    h.step();
    assert!(h.devices.admin.device(&t1()).faces.contains_key("DRV0001"));
    h.devices.admin.clear();

    // Mặt 30_001 của tài xế 1001 (đã lên máy) bị thu hồi, không có mặt thay thế.
    h.master.publish(vec![harness::credential(
        30_001,
        1001,
        Method::Face,
        "DRV0001",
        CredentialStatus::Revoked,
        2,
    )]);
    h.advance_secs(61);
    h.step();

    assert!(
        h.devices
            .admin
            .commands_for(&t1())
            .contains(&TerminalCommand::DeleteFace {
                employee_no: "DRV0001".to_string()
            })
    );
    assert!(!h.devices.admin.device(&t1()).faces.contains_key("DRV0001"));
}

/// đổi ảnh trên admin (thu hồi mặt cũ + mặt mới): máy có ảnh MỚI và không nhận lệnh xóa mặt (lệnh xóa theo mã nhân viên sẽ xóa luôn ảnh mới)
#[test]
fn replacing_a_face_leaves_the_new_image_on_the_terminals_and_never_deletes_it() {
    let mut h = Harness::new(1);
    h.step();
    h.devices.admin.clear();

    h.master.publish(vec![
        harness::credential(
            30_001,
            1001,
            Method::Face,
            "DRV0001",
            CredentialStatus::Revoked,
            2,
        ),
        harness::credential(
            30_061,
            1001,
            Method::Face,
            "DRV0001",
            CredentialStatus::Active,
            1,
        ),
        Change::Face(FaceRecord {
            credential_id: station_core::CredentialId(30_061),
            source: FaceSource::Url("http://mock.local/faces/DRV0001-moi.jpg".to_string()),
            version: 1,
        }),
    ]);
    h.advance_secs(61);
    h.step();

    let commands = h.devices.admin.commands_for(&t1());
    assert!(
        !commands
            .iter()
            .any(|c| matches!(c, TerminalCommand::DeleteFace { .. })),
        "không được xóa mặt khi đang đổi ảnh: {commands:?}"
    );
    assert_eq!(
        h.devices.admin.device(&t1()).faces.get("DRV0001"),
        Some(&FaceSource::Url(
            "http://mock.local/faces/DRV0001-moi.jpg".to_string()
        )),
        "máy phải giữ ảnh mới"
    );
}

fn driver_status(status: PartyStatus, version: u64) -> Change {
    use station_ports::master_data_source::PartyRecord;
    Change::Party(PartyRecord {
        cloud_id: "party-1001".to_string(),
        person: station_core::Person {
            id: station_core::PartyId(1001),
            kind: PartyKind::Driver,
            code: "DRV0001".to_string(),
            name: "Tuấn".to_string(),
            status,
            valid_from: None,
            valid_to: None,
        },
        plate: None,
        version,
    })
}

/// tài xế bị cấm rồi bỏ cấm: máy xóa người (cùng thẻ, mặt) lúc bị cấm, nên khi bỏ cấm máy phải có lại CẢ người, thẻ lẫn mặt,
/// không thì người về máy mà không có thẻ để xác thực
#[test]
fn unblocking_a_driver_puts_their_card_and_face_back_on_the_terminals() {
    let mut h = Harness::new(1);
    h.step();

    h.master
        .publish(vec![driver_status(PartyStatus::Blocked, 2)]);
    h.advance_secs(61);
    h.step();
    assert!(
        !h.devices.admin.device(&t1()).people.contains_key("DRV0001"),
        "bị cấm: máy xóa người"
    );

    h.master
        .publish(vec![driver_status(PartyStatus::Active, 3)]);
    h.advance_secs(61);
    h.step();

    let device = h.devices.admin.device(&t1());
    assert!(device.people.contains_key("DRV0001"), "người về lại máy");
    assert_eq!(
        device.cards_of("DRV0001"),
        vec!["DCARD0001".to_string()],
        "thẻ về lại máy"
    );
    assert!(device.faces.contains_key("DRV0001"), "mặt về lại máy");
}

/// thu hồi rồi thêm lại ĐÚNG số thẻ đó: máy phải còn thẻ (không có lệnh xóa nào chạy sau lệnh thêm)
#[test]
fn re_adding_a_revoked_card_number_leaves_the_card_on_the_terminals() {
    let mut h = Harness::new(1);
    h.step();
    h.devices.admin.clear();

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
            20_070,
            1001,
            Method::Card,
            "DCARD0001",
            CredentialStatus::Active,
            1,
        ),
    ]);
    h.advance_secs(61);
    h.step();

    assert_eq!(
        h.devices.admin.device(&t1()).cards_of("DRV0001"),
        vec!["DCARD0001".to_string()],
        "máy phải còn thẻ vừa cấp lại"
    );
}

/// Chuyển số thẻ `DCARD0001` từ tài xế 1001 (mã `DRV0001`) sang `new_owner`; kết quả: máy có thẻ đó cho chủ mới và chủ cũ hết thẻ.
/// Thứ tự xử lý hai người trên máy theo mã người (nhỏ trước), nên hai test dưới dùng chủ mới có mã nhỏ hơn và lớn hơn 1001.
fn move_card_to(
    new_owner: i64,
    new_code: &str,
    kind: PartyKind,
) -> (Harness, Vec<TerminalCommand>) {
    let mut h = Harness::new(1);
    h.step();
    h.devices.admin.clear();

    let mut changes = Vec::new();
    if new_owner > 2 {
        // Người nhận thẻ chưa có trong danh mục.
        changes.push(harness::party(harness::person(
            new_owner,
            kind,
            new_code,
            "Chủ thẻ mới",
            PartyStatus::Active,
            None,
        )));
    }
    changes.push(harness::credential(
        20_001,
        1001,
        Method::Card,
        "DCARD0001",
        CredentialStatus::Revoked,
        2,
    ));
    changes.push(harness::credential(
        20_090,
        new_owner,
        Method::Card,
        "DCARD0001",
        CredentialStatus::Active,
        1,
    ));
    h.master.publish(changes);
    h.advance_secs(61);
    h.step();
    let commands = h.devices.admin.commands_for(&t1());
    (h, commands)
}

#[allow(
    clippy::expect_used,
    reason = "hàm phụ của test: đã assert có lệnh ngay trước đó"
)]
fn position(commands: &[TerminalCommand], wanted: &TerminalCommand) -> usize {
    assert!(
        commands.contains(wanted),
        "thiếu lệnh {wanted:?} trong {commands:?}"
    );
    commands
        .iter()
        .position(|c| c == wanted)
        .expect("đã kiểm có lệnh")
}

/// thẻ chuyển từ người A (mã 1001) sang người B có mã LỚN hơn: A được xử lý trước (xóa hết thẻ), rồi B nhận thẻ; kết quả: thẻ thuộc B
#[test]
fn a_card_moved_to_a_person_processed_after_the_old_owner_ends_with_the_new_owner() {
    let (h, commands) = move_card_to(1003, "DRV0003", PartyKind::Driver);

    let old_clear = position(
        &commands,
        &TerminalCommand::DeleteAllCards {
            employee_no: "DRV0001".to_string(),
        },
    );
    let new_add = position(
        &commands,
        &TerminalCommand::UpsertCard {
            employee_no: "DRV0003".to_string(),
            card_no: "DCARD0001".to_string(),
        },
    );
    assert!(old_clear < new_add, "A trước B: {commands:?}");
    let device = h.devices.admin.device(&t1());
    assert_eq!(device.cards.get("DCARD0001"), Some(&"DRV0003".to_string()));
    assert!(device.cards_of("DRV0001").is_empty());
}

/// thẻ chuyển từ người A (mã 1001) sang người B có mã NHỎ hơn (xe mã 2): B được xử lý trước (nhận thẻ), rồi A xóa hết thẻ của mình;
/// kết quả vẫn phải là thẻ thuộc B (lệnh xóa của A không được xóa thẻ đã chuyển cho B)
#[test]
fn a_card_moved_to_a_person_processed_before_the_old_owner_still_ends_with_the_new_owner() {
    let (h, commands) = move_card_to(2, "EXP0001", PartyKind::Vehicle);

    let new_add = position(
        &commands,
        &TerminalCommand::UpsertCard {
            employee_no: "EXP0001".to_string(),
            card_no: "DCARD0001".to_string(),
        },
    );
    let old_clear = position(
        &commands,
        &TerminalCommand::DeleteAllCards {
            employee_no: "DRV0001".to_string(),
        },
    );
    assert!(new_add < old_clear, "B trước A: {commands:?}");
    let device = h.devices.admin.device(&t1());
    assert_eq!(device.cards.get("DCARD0001"), Some(&"EXP0001".to_string()));
    assert!(device.cards_of("DRV0001").is_empty());
}
