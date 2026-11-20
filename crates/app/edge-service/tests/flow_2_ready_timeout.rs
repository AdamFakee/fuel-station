//! Luồng 2: mở khóa nhưng không ai bơm (nhắc 20 s, khóa 60 s).

#[path = "common/harness.rs"]
mod harness;

use harness::{Harness, driver_face, vehicle_card};
use station_core::PumpId;
use station_ports::announcer::Prompt;
use station_ports::pump_driver::DriverCommand;
use topology_planner::PumpActivity;

fn unlocked_and_waiting() -> Harness {
    let mut h = Harness::new(1);
    h.step();
    h.present(1, driver_face());
    h.present(1, vehicle_card());
    h.step();
    assert_eq!(h.last_session_state(), "ready");
    h
}

/// 20 giây chưa bóp cò thì nhắc đúng một lần; 60 giây thì tự khóa, ghi hết giờ và báo cho cloud
#[test]
fn reminds_after_20_seconds_and_locks_after_60() {
    let mut h = unlocked_and_waiting();

    h.advance_secs(20);
    h.step();
    assert_eq!(
        h.devices.announcer.prompts_for(PumpId(1)),
        vec![Prompt::Locked, Prompt::Ready, Prompt::RemindToStart]
    );
    assert_eq!(h.last_session_state(), "ready", "chưa hết giờ");

    h.advance_secs(10);
    h.step(); // 30 s: không nhắc lần hai
    assert_eq!(
        h.devices
            .announcer
            .prompts_for(PumpId(1))
            .iter()
            .filter(|p| **p == Prompt::RemindToStart)
            .count(),
        1
    );

    h.advance_secs(30);
    h.step(); // 60 s: hết giờ
    assert_eq!(h.last_session_state(), "timed_out");
    assert_eq!(
        h.devices.announcer.prompts_for(PumpId(1)),
        vec![
            Prompt::Locked,
            Prompt::Ready,
            Prompt::RemindToStart,
            Prompt::Timeout,
            Prompt::Locked
        ]
    );
    let commands = h.sim(1).control_commands();
    assert_eq!(
        &commands[commands.len() - 2..],
        [DriverCommand::AllowOff, DriverCommand::RemoteOff]
    );
    let state = h.sim(1).snapshot();
    assert!(!state.allowed && !state.remote_on);
    assert_eq!(h.service.pump_activity(PumpId(1)), Some(PumpActivity::Idle));

    assert_eq!(
        h.count("SELECT count(*) FROM sale"),
        0,
        "không bơm thì không có giao dịch"
    );
    assert_eq!(
        h.strings("SELECT topic FROM outbox"),
        vec!["session.closed"]
    );
    h.step();
    assert_eq!(h.cloud.received().len(), 1);
}

/// bóp cò trước 60 giây thì không bị khóa
#[test]
fn pulling_the_trigger_in_time_cancels_the_timeout() {
    let mut h = unlocked_and_waiting();

    h.advance_secs(30);
    h.step();
    assert!(h.sim(1).pull_trigger());
    h.sim(1).dispense(5_000);
    h.advance_secs(1);
    h.step(); // thấy đang bơm
    h.advance_secs(120); // lâu hơn mọi hạn chờ
    h.step();

    assert_eq!(
        h.last_session_state(),
        "pumping",
        "đang bơm thì không bị hết giờ"
    );
    assert!(h.sim(1).snapshot().allowed);
}
