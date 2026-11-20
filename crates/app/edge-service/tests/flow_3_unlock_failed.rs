//! Luồng 3: bộ số từ chối, hoàn nguyên, FAULTED nếu khóa cũng lỗi.

#[path = "common/harness.rs"]
mod harness;

use harness::{Harness, driver_face, vehicle_card};
use station_core::{Ml, PumpId};
use station_ports::announcer::Prompt;
use station_ports::pump_driver::DriverCommand;
use topology_planner::PumpActivity;

/// `SetLimit` bị từ chối thì PHẢI hoàn nguyên: đóng van ngay, ghi thất bại, báo lỗi cho tài xế
#[test]
fn a_rejected_set_limit_reverts_and_closes_the_valve() {
    let mut h = Harness::new(1);
    h.step();
    h.sim(1).reject_set_limit(true);

    h.present(1, driver_face());
    h.present(1, vehicle_card());
    h.step();

    let commands = h.sim(1).control_commands();
    assert_eq!(
        &commands[2..],
        [
            DriverCommand::RemoteOn,
            DriverCommand::AllowOn,
            DriverCommand::SetLimit(Ml(500_000)), // bị từ chối
            DriverCommand::AllowOff,              // hoàn nguyên ngay
            DriverCommand::RemoteOff,
        ]
    );
    let state = h.sim(1).snapshot();
    assert!(
        !state.allowed && !state.remote_on,
        "van đóng, điều khiển từ xa tắt"
    );
    assert_eq!(h.last_session_state(), "enable_failed");
    assert!(
        h.audit().contains(&"unlock_failed::".to_string()),
        "nhật ký: {:?}",
        h.audit()
    );
    assert_eq!(
        h.devices.announcer.prompts_for(PumpId(1)),
        vec![Prompt::Locked, Prompt::Error, Prompt::Locked]
    );
    assert_eq!(h.count("SELECT count(*) FROM sale"), 0);
    assert_eq!(h.service.pump_activity(PumpId(1)), Some(PumpActivity::Idle));
    assert_eq!(
        h.strings("SELECT topic FROM outbox"),
        vec!["session.closed"]
    );
}

/// khóa cũng bị từ chối thì trụ vào FAULTED: coi như chưa an toàn, cô lập; hết sự cố thì tự thử khóa lại sau 10 giây
#[test]
fn a_rejected_lock_faults_the_pump_and_it_retries_until_locked() {
    let mut h = Harness::new(1);
    h.step();
    h.sim(1).reject_set_limit(true);
    h.sim(1).reject_allow_off(true);

    h.present(1, driver_face());
    h.present(1, vehicle_card());
    h.step();

    assert_eq!(
        h.service.pump_activity(PumpId(1)),
        Some(PumpActivity::Pumping),
        "sự cố: tuyệt đối không coi là an toàn để dừng hay đóng cổng"
    );
    assert!(
        h.sim(1).snapshot().allowed,
        "van vẫn đang mở (đó chính là sự cố)"
    );

    // Chưa tới 10 giây: chưa thử lại.
    h.advance_secs(5);
    h.step();
    assert_eq!(
        h.service.pump_activity(PumpId(1)),
        Some(PumpActivity::Pumping)
    );

    // Sự cố hết, đến hạn thử lại: khóa thành công.
    h.sim(1).reject_allow_off(false);
    h.advance_secs(6);
    h.step();
    let state = h.sim(1).snapshot();
    assert!(!state.allowed && !state.remote_on);
    assert_eq!(h.service.pump_activity(PumpId(1)), Some(PumpActivity::Idle));
}

/// trụ đang sự cố thì người quẹt tiếp bị báo lỗi, không được mở
#[test]
fn a_faulted_pump_refuses_new_unlocks() {
    let mut h = Harness::new(1);
    h.step();
    h.sim(1).reject_set_limit(true);
    h.sim(1).reject_allow_off(true);
    h.present(1, driver_face());
    h.present(1, vehicle_card());
    h.step();
    h.sim(1).clear_commands();

    h.present(1, driver_face());
    h.present(1, vehicle_card());
    h.step();

    assert!(
        !h.sim(1)
            .control_commands()
            .contains(&DriverCommand::RemoteOn),
        "không gửi lệnh mở khóa khi trụ đang sự cố"
    );
    assert!(
        h.devices
            .announcer
            .prompts_for(PumpId(1))
            .contains(&Prompt::Error)
    );
}
