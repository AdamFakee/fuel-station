//! An toàn: những tình huống mà một lỗi nhỏ có thể làm mở van nhầm hoặc mất dữ liệu.

#[path = "common/harness.rs"]
mod harness;

use harness::{Harness, driver_face, vehicle_card};
use station_core::PumpId;
use station_ports::announcer::Prompt;
use station_ports::pump_driver::DriverCommand;

/// bộ số không trả lời quá 5 giây thì từ chối mở khóa (không mở theo một trạng thái đã cũ), báo lỗi, không tạo phiên
#[test]
fn refuses_to_unlock_when_the_pump_status_is_stale() {
    let mut h = Harness::new(1);
    h.step();
    h.sim(1).set_offline(true);
    h.advance_secs(10);

    h.present(1, driver_face());
    h.present(1, vehicle_card());
    h.step();

    assert!(
        !h.sim(1)
            .control_commands()
            .contains(&DriverCommand::RemoteOn),
        "không gửi lệnh mở khóa"
    );
    assert_eq!(h.count("SELECT count(*) FROM fuel_session"), 0);
    assert!(
        h.devices
            .announcer
            .prompts_for(PumpId(1))
            .contains(&Prompt::Error)
    );
}

/// bộ số trở lại thì mở khóa được bình thường
#[test]
fn unlocks_normally_once_the_pump_answers_again() {
    let mut h = Harness::new(1);
    h.step();
    h.sim(1).set_offline(true);
    h.advance_secs(10);
    h.step();
    h.sim(1).set_offline(false);

    h.present(1, driver_face());
    h.present(1, vehicle_card());
    h.step();

    assert_eq!(h.last_session_state(), "ready");
}

/// mất liên lạc khi đang bơm (hỏi hụt 3 lần liên tiếp): coi là đứt giữa chừng, cố khóa, phiên `aborted`
#[test]
fn losing_the_pump_while_pumping_aborts_the_session() {
    let mut h = Harness::new(1);
    h.step();
    h.present(1, driver_face());
    h.present(1, vehicle_card());
    h.step();
    assert!(h.sim(1).pull_trigger());
    h.sim(1).dispense(2_000);
    h.advance_secs(1);
    h.step();
    assert_eq!(h.last_session_state(), "pumping");

    h.sim(1).set_offline(true);
    for _ in 0..3 {
        h.advance_secs(1);
        h.step(); // 3 lần hỏi hụt liên tiếp
    }

    assert_eq!(h.last_session_state(), "aborted");
    assert_eq!(
        h.count("SELECT count(*) FROM sale"),
        0,
        "bơm dở: không có giao dịch hoàn tất"
    );
}

/// bộ số báo lượng đã bơm đúng như đã bơm, không làm tròn hay mất mililít
#[test]
fn the_recorded_volume_is_exactly_what_the_pump_reported() {
    let mut h = Harness::new(1);
    h.step();
    h.present(1, driver_face());
    h.present(1, vehicle_card());
    h.step();

    assert!(h.sim(1).pull_trigger());
    h.sim(1).dispense(13_579);
    h.advance_secs(1);
    h.step();
    h.sim(1).release_trigger();
    h.advance_secs(1);
    h.step();

    assert_eq!(h.count("SELECT pumped_ml FROM sale"), 13_579);
}

/// hai lần bơm liên tiếp: mỗi lần một giao dịch, số thứ tự tăng, và không lần nào lẫn sang lần kia
#[test]
fn two_consecutive_sales_are_recorded_separately() {
    let mut h = Harness::new(1);
    h.complete_one_sale();

    h.present(1, driver_face());
    h.present(1, vehicle_card());
    h.step();
    assert!(h.sim(1).pull_trigger());
    h.sim(1).dispense(7_000);
    h.advance_secs(1);
    h.step();
    h.sim(1).release_trigger();
    h.advance_secs(1);
    h.step();

    assert_eq!(h.count("SELECT count(*) FROM sale"), 2);
    assert_eq!(
        h.strings("SELECT pumped_ml || ':' || seq FROM sale ORDER BY id"),
        vec!["25825:1", "7000:2"]
    );
    assert_eq!(
        h.count("SELECT count(*) FROM fuel_session WHERE state = 'completed'"),
        2
    );
}
