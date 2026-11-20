//! Luồng 8: thu hồi thẻ có hiệu lực ngay.

#[path = "common/harness.rs"]
mod harness;

use harness::{Harness, driver_card};
use station_core::{CredentialStatus, Method, PumpId, RejectReason, TerminalId};
use station_ports::announcer::Prompt;
use station_ports::terminal_admin::TerminalCommand;

fn revoke_driver_card() -> Vec<station_ports::master_data_source::Change> {
    vec![harness::credential(
        20_001,
        1001,
        Method::Card,
        "DCARD0001",
        CredentialStatus::Revoked,
        2,
    )]
}

/// thu hồi thẻ: ngay khi dữ liệu về, quẹt lại bị từ chối `Blocked`, và thẻ bị xóa khỏi máy chấm công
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
    assert!(
        h.devices
            .admin
            .commands_for(&TerminalId::new("T1"))
            .contains(&TerminalCommand::DeleteCard {
                card_no: "DCARD0001".to_string()
            })
    );
}

/// máy chấm công offline lúc thu hồi: thẻ VẪN bị từ chối ngay (dữ liệu cục bộ là nguồn sự thật), việc xóa trên máy làm sau
#[test]
fn revocation_is_effective_even_while_the_terminal_is_offline() {
    let mut h = Harness::new(1);
    h.step();
    h.devices.admin.set_offline(&TerminalId::new("T1"), true);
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
        h.devices
            .admin
            .commands_for(&TerminalId::new("T1"))
            .is_empty(),
        "máy offline: chưa xóa được"
    );

    // Máy bật lại, đến hạn thử: thẻ được xóa.
    h.devices.admin.set_offline(&TerminalId::new("T1"), false);
    h.advance_secs(30);
    h.step();
    assert!(
        h.devices
            .admin
            .commands_for(&TerminalId::new("T1"))
            .contains(&TerminalCommand::DeleteCard {
                card_no: "DCARD0001".to_string()
            })
    );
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
