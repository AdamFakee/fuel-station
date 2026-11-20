//! Luồng 4: có người bơm khi cột đang khóa.

#[path = "common/harness.rs"]
mod harness;

use harness::Harness;
use station_core::PumpId;
use station_ports::pump_driver::{DriverCommand, DriverState};
use topology_planner::PumpActivity;

/// bơm ngoài hệ thống (bộ số khởi động lại về thủ công, ai đó bơm tay): chiếm lại quyền điều khiển, khóa, cảnh báo; không có phiên hay giao dịch
#[test]
fn pumping_while_locked_is_taken_over_and_locked_without_a_sale() {
    let mut h = Harness::new(1);
    h.step();
    h.sim(1).clear_commands();

    h.sim(1).start_external_pumping(300);
    h.advance_secs(1);
    h.step();

    let commands = h.sim(1).control_commands();
    assert_eq!(
        commands,
        vec![
            DriverCommand::RemoteOn,
            DriverCommand::AllowOff,
            DriverCommand::RemoteOff
        ],
        "chiếm quyền điều khiển, cắt van, rồi trả về trạng thái khóa"
    );
    let state = h.sim(1).snapshot();
    assert_eq!(
        state.status,
        DriverState::Finished,
        "cắt van thì lần bơm kết thúc"
    );
    assert!(!state.allowed && !state.remote_on);
    assert_eq!(
        h.count("SELECT count(*) FROM fuel_session"),
        0,
        "không thuộc phiên nào"
    );
    assert_eq!(h.count("SELECT count(*) FROM sale"), 0);
    assert_eq!(h.service.pump_activity(PumpId(1)), Some(PumpActivity::Idle));
}

/// kết quả `Finished` cũ của lần bơm trước (bộ số giữ tới lần bơm mới) không bị coi là bơm lậu
#[test]
fn a_stale_finished_status_is_not_mistaken_for_new_pumping() {
    let mut h = Harness::new(1);
    h.complete_one_sale(); // bộ số giờ đang giữ `Finished` của lần bơm đó
    h.sim(1).clear_commands();

    h.advance_secs(5);
    h.step();
    h.advance_secs(5);
    h.step();

    assert!(
        h.sim(1).control_commands().is_empty(),
        "chỉ hỏi trạng thái, không gửi lệnh nào"
    );
    assert_eq!(h.count("SELECT count(*) FROM sale"), 1);
}
