//! Luồng 5: xác thực bị từ chối (Unknown, Blocked, Expired).

#[path = "common/harness.rs"]
mod harness;

use harness::{
    Harness, blocked_driver_card, driver_face, expired_vehicle_card, unknown_card, vehicle_card,
};
use station_core::{PumpId, RejectReason};
use station_ports::announcer::Prompt;

/// từng lý do từ chối: thông báo đúng lý do, ghi nhật ký (cả từ chối), không mở khóa, không có phiên
#[test]
fn each_rejection_is_announced_logged_and_never_unlocks() {
    let mut h = Harness::new(1);
    h.step();

    for credential in [
        unknown_card(),
        blocked_driver_card(),
        expired_vehicle_card(),
    ] {
        h.present(1, credential);
        h.step();
    }

    assert_eq!(
        h.devices.announcer.prompts_for(PumpId(1)),
        vec![
            Prompt::Locked, // khóa lúc khởi động
            Prompt::Rejected(RejectReason::Unknown),
            Prompt::Rejected(RejectReason::Blocked),
            Prompt::Rejected(RejectReason::Expired),
        ]
    );
    assert_eq!(
        h.audit(),
        vec![
            "credential:reject:Unknown",
            "credential:reject:Blocked",
            "credential:reject:Expired"
        ]
    );
    assert_eq!(
        h.sim(1).control_commands().len(),
        2,
        "chỉ có hai lệnh khóa lúc khởi động"
    );
    assert_eq!(h.count("SELECT count(*) FROM fuel_session"), 0);
}

/// người hợp lệ quẹt lẻ (chưa đủ cặp) thì không mở; quẹt hai tài xế (không có xe) cũng không
#[test]
fn a_lone_or_wrong_kind_pair_does_not_unlock() {
    let mut h = Harness::new(1);
    h.step();

    h.present(1, driver_face());
    h.step();
    h.present(1, harness::driver_card()); // lại là tài xế: thay chỗ tài xế, vẫn thiếu xe
    h.step();

    assert_eq!(
        h.sim(1).control_commands().len(),
        2,
        "chưa đủ tài xế và xe: không mở khóa"
    );
    assert_eq!(h.count("SELECT count(*) FROM fuel_session"), 0);
}

/// xe quẹt sau 60 giây không được ghép với tài xế đã quẹt từ trước (cửa sổ ghép cặp), và việc hết hạn được ghi lại
#[test]
fn a_vehicle_arriving_after_the_window_is_not_paired_with_the_old_driver() {
    let mut h = Harness::new(1);
    h.step();

    h.present(1, driver_face());
    h.step();
    h.advance_secs(61);
    h.present(1, vehicle_card());
    h.step();

    assert_eq!(h.sim(1).control_commands().len(), 2, "không mở khóa");
    assert!(
        h.audit().contains(&"pair_expired::".to_string()),
        "nhật ký: {:?}",
        h.audit()
    );
}

/// cùng một sự kiện của máy đến hai lần (alertStream và truy vấn bù) chỉ xử lý một lần
#[test]
fn the_same_terminal_event_is_processed_once() {
    let mut h = Harness::new(1);
    h.step();
    let terminal = h.devices.terminal("T1");

    terminal.present(unknown_card(), h.now(), 77);
    terminal.present(unknown_card(), h.now(), 77);
    h.step();

    assert_eq!(h.audit(), vec!["credential:reject:Unknown"]);
    assert_eq!(
        h.devices
            .announcer
            .prompts_for(PumpId(1))
            .iter()
            .filter(|p| matches!(p, Prompt::Rejected(_)))
            .count(),
        1
    );
}
