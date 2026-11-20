//! Luồng 10: server tắt một trụ khi đang chạy (chờ khóa mới dừng).

#[path = "common/harness.rs"]
mod harness;

use harness::{Harness, driver_face, pump_change, vehicle_card};
use station_core::PumpId;
use station_ports::pump_driver::DriverCommand;
use topology_planner::PumpActivity;

/// trụ đang bơm mà server tắt: KHÔNG dừng giữa chừng; bơm xong, khóa lại rồi mới dừng. Trụ khác không bị ảnh hưởng.
#[test]
fn a_pump_being_used_is_stopped_only_after_it_is_locked() {
    let mut h = Harness::new(2);
    h.step();
    h.present(1, driver_face());
    h.present(1, vehicle_card());
    h.step();
    assert!(h.sim(1).pull_trigger());
    h.sim(1).dispense(8_000);
    h.advance_secs(1);
    h.step();
    assert_eq!(h.last_session_state(), "pumping");
    h.sim(1).clear_commands();

    // Server tắt trụ 1 (version 2). Chu kỳ đồng bộ kế tiếp kéo về.
    h.master.publish(vec![pump_change(1, false, 2)]);
    h.advance_secs(61);
    h.step();
    assert_eq!(
        h.service.running_pumps(),
        vec![PumpId(1), PumpId(2)],
        "đang bơm: chưa được dừng"
    );
    assert_eq!(
        h.service.pump_activity(PumpId(1)),
        Some(PumpActivity::Pumping)
    );
    assert!(
        !h.sim(1)
            .control_commands()
            .contains(&DriverCommand::AllowOff),
        "không cắt van giữa chừng"
    );
    assert_eq!(h.sim(1).snapshot().dispensed.0, 8_000);

    // Bơm xong và khóa lại: vòng sau mới dừng trụ 1.
    h.sim(1).release_trigger();
    h.advance_secs(1);
    h.step();
    assert_eq!(h.service.pump_activity(PumpId(1)), Some(PumpActivity::Idle));
    h.step();
    assert_eq!(
        h.service.running_pumps(),
        vec![PumpId(2)],
        "đã khóa: dừng trụ 1"
    );
    assert_eq!(
        h.count("SELECT count(*) FROM sale"),
        1,
        "giao dịch đang bơm không mất"
    );
}

/// trụ rảnh bị tắt thì dừng ngay; bật lại thì chạy lại
#[test]
fn an_idle_pump_is_stopped_at_once_and_started_again_when_re_enabled() {
    let mut h = Harness::new(2);
    h.step();

    h.master.publish(vec![pump_change(2, false, 2)]);
    h.advance_secs(61);
    h.step();
    assert_eq!(h.service.running_pumps(), vec![PumpId(1)]);

    h.master.publish(vec![pump_change(2, true, 3)]);
    h.advance_secs(61);
    h.step();
    assert_eq!(h.service.running_pumps(), vec![PumpId(1), PumpId(2)]);
}

/// đang chờ ghép cặp (đã quẹt một bên) thì vẫn dừng được (trụ khóa), phiên chờ bị bỏ
#[test]
fn a_pump_with_a_pending_pairing_can_be_stopped_because_it_is_locked() {
    let mut h = Harness::new(1);
    h.step();
    h.present(1, driver_face());
    h.step();
    assert_eq!(
        h.service.pump_activity(PumpId(1)),
        Some(PumpActivity::SessionPending)
    );

    h.master.publish(vec![pump_change(1, false, 2)]);
    h.advance_secs(61);
    h.step();

    assert!(h.service.running_pumps().is_empty());
}
