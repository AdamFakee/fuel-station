//! Unit test của `station-testkit`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Test chưa viết có `#[ignore = "TODO: ..."]` và thân `panic!`: bỏ `ignore` mà quên viết thì test ĐỎ (không đạt giả).
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

use std::time::Duration;

use station_core::{Credential, DurationMs, ErrorKind, Method, Ml, PumpId, TerminalId, TimeMs};
use station_ports::announcer::{Announcer, Prompt};
use station_ports::clock::Clock;
use station_ports::identity_source::IdentitySource;
use station_ports::pump_driver::{DriverCommand, DriverReply, DriverState, PumpDriver};
use station_ports::terminal_admin::{TerminalAdmin, TerminalCommand};

use crate::announcer::RecordingAnnouncer;
use crate::clock::ManualClock;
use crate::identity::FakeIdentitySource;
use crate::pump::SimPump;
use crate::terminal::FakeTerminalAdmin;

fn card(code: &str) -> Credential {
    Credential {
        method: Method::Card,
        external_id: code.to_string(),
    }
}

/// ManualClock không tự chạy
#[test]
fn manual_clock_advances_only_when_told() {
    let clock = ManualClock::new(1_000);
    let shared = clock.clone();

    assert_eq!(clock.now(), TimeMs(1_000));
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(clock.now(), TimeMs(1_000), "không tự chạy");
    shared.advance(DurationMs(500));

    assert_eq!(clock.now(), TimeMs(1_500), "bản sao dùng chung thời gian");
}

/// đúng thứ tự đã nạp; hết thì None; mất kết nối là lỗi thử lại được
#[test]
fn fake_identity_source_replays_in_order() {
    let (mut source, handle) = FakeIdentitySource::new(TerminalId::new("T1"));
    handle.present(card("A"), TimeMs(1), 1);
    handle.present(card("B"), TimeMs(2), 2);
    handle.disconnect();

    let first = source
        .next_event(DurationMs(0))
        .expect("không lỗi")
        .expect("có");
    let second = source
        .next_event(DurationMs(0))
        .expect("không lỗi")
        .expect("có");
    let dropped = source.next_event(DurationMs(0)).expect_err("mất kết nối");
    let empty = source.next_event(DurationMs(10)).expect("không lỗi");

    assert_eq!(
        (
            first.credential.external_id.as_str(),
            second.credential.external_id.as_str()
        ),
        ("A", "B")
    );
    assert!(dropped.is_retryable());
    assert_eq!(empty, None);
}

/// ghi lại đủ, theo từng trụ; tắt thì lỗi và không ghi
#[test]
fn recording_announcer_captures_calls() {
    let announcer = RecordingAnnouncer::new();
    announcer
        .announce(PumpId(1), Prompt::Ready)
        .expect("không lỗi");
    announcer
        .announce(PumpId(2), Prompt::Locked)
        .expect("không lỗi");
    announcer.set_offline(true);
    let failed = announcer.announce(PumpId(1), Prompt::Error);

    assert!(failed.is_err());
    assert_eq!(announcer.calls().len(), 2);
    assert_eq!(announcer.prompts_for(PumpId(1)), vec![Prompt::Ready]);
}

/// SimPump: mở khóa đúng thứ tự, bóp cò, bơm tới giới hạn thì tự kết thúc, AllowOff cắt van
#[test]
fn sim_pump_follows_the_montech_cycle() {
    let (mut pump, handle) = SimPump::new(10);
    assert!(!handle.pull_trigger(), "chưa mở khóa thì không bơm được");

    pump.send(DriverCommand::RemoteOn).expect("ok");
    pump.send(DriverCommand::AllowOn).expect("ok");
    pump.send(DriverCommand::SetLimit(Ml(1_000))).expect("ok");
    assert!(handle.pull_trigger());
    handle.dispense(400);
    let mid = pump.send(DriverCommand::ReadStatus).expect("ok");
    handle.dispense(900); // vượt giới hạn: dừng ở 1000
    let done = pump.send(DriverCommand::ReadStatus).expect("ok");

    assert_eq!(
        mid,
        DriverReply::Status {
            state: DriverState::Pumping,
            dispensed: Ml(400),
            sale_seq: 11
        }
    );
    assert_eq!(
        done,
        DriverReply::Status {
            state: DriverState::Finished,
            dispensed: Ml(1_000),
            sale_seq: 11
        }
    );
    pump.send(DriverCommand::AllowOff).expect("ok");
    assert!(!handle.snapshot().allowed);
    assert_eq!(handle.control_commands().len(), 4);
}

/// SimPump: các công tắc lỗi (offline, từ chối SetLimit, từ chối AllowOff)
#[test]
fn sim_pump_failure_switches_work() {
    let (mut pump, handle) = SimPump::new(0);
    pump.send(DriverCommand::RemoteOn).expect("ok");
    handle.reject_set_limit(true);
    handle.reject_allow_off(true);
    handle.set_offline(true);

    let offline = pump.send(DriverCommand::ReadStatus).expect_err("offline");
    handle.set_offline(false);
    let limit = pump
        .send(DriverCommand::SetLimit(Ml(1)))
        .expect_err("từ chối");
    let off = pump.send(DriverCommand::AllowOff).expect_err("từ chối");

    assert_eq!(offline.kind(), ErrorKind::Timeout);
    assert_eq!(
        (limit.kind(), off.kind()),
        (ErrorKind::Rejected, ErrorKind::Rejected)
    );
}

/// FakeTerminalAdmin: ghi lệnh, giả lập máy tắt và từ chối
#[test]
fn fake_terminal_admin_records_and_simulates_failures() {
    let admin = FakeTerminalAdmin::new();
    let t1 = TerminalId::new("T1");
    let command = TerminalCommand::DeleteCard {
        card_no: "1".to_string(),
    };
    admin.apply(&t1, &command).expect("ok");
    admin.set_offline(&t1, true);
    let offline = admin.apply(&t1, &command).expect_err("tắt");
    admin.set_offline(&t1, false);
    admin.set_rejecting(&t1, true);
    let rejected = admin.apply(&t1, &command).expect_err("từ chối");

    assert!(offline.is_retryable());
    assert!(!rejected.is_retryable());
    assert_eq!(admin.commands_for(&t1), vec![command]);
}

/// FakeTerminalAdmin giữ trạng thái máy như máy thật: thẻ khóa theo số thẻ (đổi chủ khi thêm lại), xóa người xóa luôn thẻ và mặt,
/// thêm thẻ cho người chưa có bị từ chối, xóa hết thẻ không xóa người
#[test]
fn fake_terminal_admin_models_the_device_state() {
    let admin = FakeTerminalAdmin::new();
    let t1 = TerminalId::new("T1");
    let person = |code: &str| TerminalCommand::UpsertPerson {
        employee_no: code.to_string(),
        name: code.to_string(),
        valid_from: None,
        valid_to: None,
    };
    let card = |code: &str, card_no: &str| TerminalCommand::UpsertCard {
        employee_no: code.to_string(),
        card_no: card_no.to_string(),
    };

    let early = admin
        .apply(&t1, &card("A", "X"))
        .expect_err("chưa có người");
    admin.apply(&t1, &person("A")).expect("ok");
    admin.apply(&t1, &person("B")).expect("ok");
    admin.apply(&t1, &card("A", "X")).expect("ok");
    admin
        .apply(&t1, &card("B", "X"))
        .expect("thẻ đã có thì đổi chủ");
    admin.apply(&t1, &card("A", "Y")).expect("ok");

    assert!(!early.is_retryable());
    assert_eq!(admin.device(&t1).cards_of("B"), vec!["X".to_string()]);
    assert_eq!(admin.device(&t1).cards_of("A"), vec!["Y".to_string()]);

    admin
        .apply(
            &t1,
            &TerminalCommand::DeleteAllCards {
                employee_no: "A".to_string(),
            },
        )
        .expect("ok");
    assert!(admin.device(&t1).cards_of("A").is_empty());
    assert_eq!(admin.device(&t1).people.len(), 2, "người còn nguyên");

    admin
        .apply(
            &t1,
            &TerminalCommand::DeletePerson {
                employee_no: "B".to_string(),
            },
        )
        .expect("ok");
    assert!(admin.device(&t1).cards.is_empty(), "xóa người xóa luôn thẻ");
}
