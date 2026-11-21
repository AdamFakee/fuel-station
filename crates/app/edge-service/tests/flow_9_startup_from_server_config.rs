//! Luồng 9: khởi động, lấy cấu hình trạm từ server rồi dựng 3 trụ (chưa có mạng thì chờ).

#[path = "common/harness.rs"]
mod harness;

use harness::Harness;
use station_core::PumpId;
use station_ports::pump_driver::DriverCommand;
use sync_fsm::{Stage, State};

/// chưa có mạng và chưa lưu gì: không chạy trụ nào, chờ và thử lại theo lùi lịch; có mạng thì dựng đủ 3 trụ, mỗi trụ khóa bộ số lúc khởi động
#[test]
fn waits_for_the_server_then_builds_three_pumps_and_locks_each_one() {
    let mut h = Harness::new(3);
    h.master.set_online(false);

    // Chưa có mạng: không có gì để chạy.
    h.step();
    assert!(h.service.running_pumps().is_empty());
    assert!(matches!(
        h.service.sync_state(),
        State::Failed {
            stage: Stage::Pull,
            ..
        }
    ));

    // Vẫn chưa có mạng, thử lại theo lùi lịch: vẫn chờ, không sập.
    h.advance_secs(10);
    h.step();
    assert!(h.service.running_pumps().is_empty());

    // Có mạng: kéo cấu hình, dựng 3 trụ trong cùng vòng.
    h.master.set_online(true);
    h.advance_secs(400);
    h.step();
    assert_eq!(
        h.service.running_pumps(),
        vec![PumpId(1), PumpId(2), PumpId(3)]
    );
    for pump in 1..=3 {
        assert_eq!(
            h.sim(pump).control_commands(),
            vec![DriverCommand::RemoteOn, DriverCommand::AllowOff],
            "trụ {pump} bật điều khiển từ xa rồi khóa bộ số lúc khởi động (bộ số có thể đang ở trạng thái lạ sau mất điện)"
        );
    }
    assert_eq!(h.count("SELECT count(*) FROM pump"), 3);
}

/// cấu hình từ server sai (hai trụ cùng cổng COM) thì từ chối cả bản, không dựng trụ nào nửa vời
#[test]
fn an_invalid_server_configuration_is_rejected_as_a_whole() {
    use station_core::{PumpId as Pump, SensorSerial};
    use station_ports::master_data_source::{Change, SensorRecord};

    let mut changes = harness::topology(2);
    // Trụ 2 dùng cùng COM1 với trụ 1.
    for change in &mut changes {
        if let Change::Sensor(SensorRecord {
            pump_id, com_port, ..
        }) = change
        {
            if *pump_id == Pump(2) {
                *com_port = "COM1".to_string();
            }
        }
    }
    let mut h = Harness::with_changes(changes);

    h.step();

    // DB cục bộ cũng chặn (UNIQUE com_port): bản bị từ chối, không có trụ nào chạy.
    assert!(h.service.running_pumps().is_empty());
    let _ = SensorSerial(0);
}

/// một trụ không mở được (cổng COM lỗi) không cản các trụ khác chạy; vòng sau tự thử lại và dựng được khi cổng đã ổn
#[test]
fn a_pump_that_cannot_start_does_not_stop_the_others_and_is_retried() {
    let mut h = Harness::new(3);
    h.devices.set_pump_port_broken(1235, true); // cảm biến của trụ 2

    h.step();
    assert_eq!(
        h.service.running_pumps(),
        vec![PumpId(1), PumpId(3)],
        "trụ 2 chưa chạy, trụ 1 và 3 vẫn chạy"
    );

    h.devices.set_pump_port_broken(1235, false);
    h.step();
    assert_eq!(
        h.service.running_pumps(),
        vec![PumpId(1), PumpId(2), PumpId(3)],
        "vòng sau tự dựng được trụ 2"
    );
    assert_eq!(
        h.sim(2).control_commands(),
        vec![DriverCommand::RemoteOn, DriverCommand::AllowOff]
    );
}
