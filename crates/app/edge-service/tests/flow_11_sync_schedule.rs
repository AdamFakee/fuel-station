//! Luồng 11: lịch đồng bộ. Kéo từ server mỗi 60 giây, đẩy xuống máy chấm công tính riêng từng máy: một bên lỗi không làm bên kia dừng.

#[path = "common/harness.rs"]
mod harness;

use harness::{Harness, topology};
use station_core::{PartyKind, PartyStatus, TerminalId};
use station_ports::master_data_source::Change;

fn t(id: &str) -> TerminalId {
    TerminalId::new(id)
}

/// Chạy `secs` giây, mỗi nửa giây một vòng như dịch vụ thật.
fn run_for(h: &mut Harness, secs: u64) {
    for _ in 0..secs * 2 {
        h.advance_ms(500);
        h.step();
    }
}

fn new_driver(code: &str, id: i64) -> Vec<Change> {
    vec![harness::party(harness::person(
        id,
        PartyKind::Driver,
        code,
        "Người mới",
        PartyStatus::Active,
        None,
    ))]
}

fn has_person(h: &Harness, terminal: &str, code: &str) -> bool {
    h.devices
        .admin
        .device(&t(terminal))
        .people
        .contains_key(code)
}

/// trụ không mở được cổng COM không kéo theo đồng bộ: vẫn đúng một lần kéo mỗi 60 giây
#[test]
fn a_pump_that_cannot_open_its_port_does_not_trigger_extra_syncs() {
    let mut h = Harness::new(2);
    h.devices.set_pump_port_broken(1235, true);
    h.step();
    let before = h.master.pulls();

    run_for(&mut h, 55);
    assert_eq!(
        h.master.pulls(),
        before,
        "chưa đến 60 giây thì không kéo thêm"
    );

    run_for(&mut h, 10);
    assert_eq!(h.master.pulls(), before + 1);
}

/// trụ không mở được thì thử mở lại mỗi giây một lần, không phải mỗi vòng; cổng ổn lại thì chạy
#[test]
fn a_broken_pump_port_is_retried_once_a_second() {
    let mut h = Harness::new(2);
    h.devices.set_pump_port_broken(1235, true);
    h.step();
    let before = h.devices.driver_attempts(1235);

    run_for(&mut h, 10);
    let attempts = h.devices.driver_attempts(1235) - before;
    assert!(
        (9..=10).contains(&attempts),
        "10 giây thử khoảng 10 lần, được {attempts}"
    );

    h.devices.set_pump_port_broken(1235, false);
    run_for(&mut h, 2);
    assert_eq!(h.service.running_pumps().len(), 2);
}

/// một máy chấm công mất kết nối lâu không làm trạm ngừng kéo: máy còn lại vẫn nhận người mới; máy kia sống lại thì được đẩy bù
#[test]
fn an_offline_terminal_never_stops_the_pull_or_the_other_terminals() {
    let mut h = Harness::new(2);
    h.devices.admin.set_offline(&t("T1"), true);
    h.step();

    run_for(&mut h, 20 * 60);
    let before = h.master.pulls();
    run_for(&mut h, 5 * 60);
    let pulls = h.master.pulls() - before;
    assert!(
        (4..=5).contains(&pulls),
        "5 phút phải kéo khoảng 5 lần, được {pulls}"
    );

    h.master.publish(new_driver("DRV0099", 1099));
    run_for(&mut h, 62);
    assert!(
        has_person(&h, "T2", "DRV0099"),
        "máy còn sống nhận người mới"
    );

    h.devices.admin.set_offline(&t("T1"), false);
    run_for(&mut h, 62);
    assert!(has_person(&h, "T1", "DRV0099"), "máy sống lại được đẩy bù");
    assert!(has_person(&h, "T1", "DRV0001"));
}

/// máy mất kết nối được thử lại thưa dần, tối đa 60 giây một lần
#[test]
fn an_offline_terminal_is_not_hammered() {
    let mut h = Harness::new(1);
    h.devices.admin.set_offline(&t("T1"), true);
    h.step();

    run_for(&mut h, 10 * 60);
    let attempts = h.devices.admin.attempts_for(&t("T1"));
    assert!(
        (10..=20).contains(&attempts),
        "10 phút: được {attempts} lần gọi"
    );
}

/// máy từ chối đăng nhập vẫn bị hoãn đủ 30 phút, kể cả khi có trụ lỗi cổng và cấu hình của máy KHÁC thay đổi
#[test]
fn a_refused_login_stays_on_hold_whatever_happens_to_other_pumps() {
    let mut h = Harness::new(2);
    h.devices.admin.set_unauthorized(&t("T1"), true);
    h.devices.set_pump_port_broken(1235, true);
    h.step();
    assert_eq!(h.devices.admin.attempts_for(&t("T1")), 1);

    run_for(&mut h, 5 * 60);
    let mut other = topology(2).split_off(5);
    for change in &mut other {
        if let Change::Terminal(record) = change {
            record.username = "admin2".to_string();
            record.version = 2;
        }
    }
    h.master.publish(other);
    run_for(&mut h, 20 * 60);

    assert_eq!(h.devices.admin.attempts_for(&t("T1")), 1);
}

/// mất mạng tới server lâu rồi có lại: trạm tự kéo tiếp, không cần ai bấm
#[test]
fn the_pull_resumes_on_its_own_after_a_long_server_outage() {
    let mut h = Harness::new(1);
    h.step();
    h.master.set_online(false);
    run_for(&mut h, 20 * 60);

    h.master.publish(new_driver("DRV0099", 1099));
    h.master.set_online(true);
    run_for(&mut h, 62);

    assert!(has_person(&h, "T1", "DRV0099"));
}

/// server mất mạng thì người đang chờ vẫn được đẩy xuống máy vừa sống lại
#[test]
fn pending_people_are_pushed_even_while_the_server_is_unreachable() {
    let mut h = Harness::new(1);
    h.devices.admin.set_offline(&t("T1"), true);
    h.step();
    h.master.set_online(false);
    run_for(&mut h, 3 * 60);

    h.devices.admin.set_offline(&t("T1"), false);
    run_for(&mut h, 62);

    assert!(has_person(&h, "T1", "DRV0001"));
}
