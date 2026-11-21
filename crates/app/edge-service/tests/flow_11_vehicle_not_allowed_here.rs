//! Luồng 11: xe có trong danh mục nhưng không được phép đổ ở cửa hàng này.

#[path = "common/harness.rs"]
mod harness;

use harness::Harness;
use station_core::{
    Credential, CredentialStatus, Method, PartyId, PartyKind, PartyStatus, Person, PumpId,
    RejectReason,
};
use station_ports::announcer::Prompt;
use station_ports::master_data_source::{Change, PartyRecord};

const OTHER_STORE_CARD: &str = "OTHERCARD";

/// Xe `OTH0001` (id 3) kèm thẻ, với cờ `allowed_here` và phiên bản cho trước.
fn other_store_vehicle(allowed_here: bool, version: u64) -> Vec<Change> {
    vec![
        Change::Party(PartyRecord {
            person: Person {
                id: PartyId(3),
                kind: PartyKind::Vehicle,
                code: "OTH0001".to_string(),
                name: "Xe cửa hàng khác".to_string(),
                status: PartyStatus::Active,
                valid_from: None,
                valid_to: None,
                allowed_here,
            },
            plate: Some("29C-999.99".to_string()),
            cloud_id: "party-3".to_string(),
            version,
        }),
        harness::credential(
            10_003,
            3,
            Method::Card,
            OTHER_STORE_CARD,
            CredentialStatus::Active,
            1,
        ),
    ]
}

fn other_store_card() -> Credential {
    Credential {
        method: Method::Card,
        external_id: OTHER_STORE_CARD.to_string(),
    }
}

/// xe sai cửa hàng bị từ chối `NotAllowedHere` (thông báo, ghi nhật ký, không mở khóa); khi cloud cho phép thì quẹt lại được nhận
#[test]
fn a_vehicle_not_allowed_here_is_rejected_until_the_cloud_allows_it() {
    let mut h = Harness::new(1);
    h.master.publish(other_store_vehicle(false, 1));
    h.advance_secs(61);
    h.step();

    h.present(1, other_store_card());
    h.step();

    assert_eq!(
        h.devices.announcer.prompts_for(PumpId(1)).last(),
        Some(&Prompt::Rejected(RejectReason::NotAllowedHere))
    );
    assert_eq!(
        h.audit().last().map(String::as_str),
        Some("credential:reject:NotAllowedHere")
    );
    assert_eq!(h.count("SELECT count(*) FROM fuel_session"), 0);

    // Cloud cho phép xe ở cửa hàng này (phiên bản mới của xe).
    h.master.publish(other_store_vehicle(true, 2));
    h.advance_secs(61);
    h.step();
    h.present(1, other_store_card());
    h.step();

    assert_eq!(
        h.audit().last().map(String::as_str),
        Some("credential:accept:")
    );
}
