//! Luồng 10: server tắt một trụ khi đang chạy: chờ khóa mới dừng, dọn người trên máy chấm công rồi mới xóa cấu hình trụ ở trạm.
//! Bật lại thì server gửi lại đủ trụ, cảm biến, máy chấm công.

#[path = "common/harness.rs"]
mod harness;

use harness::{Harness, driver_face, pump_change, topology, vehicle_card};
use station_core::{PumpId, TerminalId};
use station_ports::master_data_source::Change;
use station_ports::pump_driver::DriverCommand;
use station_ports::terminal_admin::TerminalCommand;
use topology_planner::PumpActivity;

fn terminal(n: u32) -> TerminalId {
    TerminalId::new(format!("T{n}"))
}

/// Thứ server gửi khi bật lại trụ `n`: trụ, cảm biến, máy chấm công, đều tăng version.
fn reactivated(n: usize, version: u64) -> Vec<Change> {
    let mut changes: Vec<Change> = topology(n).split_off((n - 1) * 3);
    for change in &mut changes {
        match change {
            Change::Pump(record) => record.version = version,
            Change::Sensor(record) => record.version = version,
            Change::Terminal(record) => record.version = version,
            _ => {}
        }
    }
    changes
}

fn deleted_people(h: &Harness, n: u32) -> usize {
    h.devices
        .admin
        .commands_for(&terminal(n))
        .iter()
        .filter(|command| matches!(command, TerminalCommand::DeletePerson { .. }))
        .count()
}

fn pump_rows(h: &Harness, table: &str, column: &str, pump: u32) -> i64 {
    h.count(&format!(
        "SELECT count(*) FROM {table} WHERE {column} = {pump}"
    ))
}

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
    assert_eq!(
        pump_rows(&h, "pump", "id", 1),
        1,
        "đang bơm: chưa xóa cấu hình"
    );
    assert!(!h.devices.admin.device(&terminal(1)).people.is_empty());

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
    h.step();
    assert!(h.devices.admin.device(&terminal(1)).people.is_empty());
    assert_eq!(pump_rows(&h, "pump", "id", 1), 0, "đã dọn xong: xóa trụ");
    assert_eq!(
        h.count("SELECT count(*) FROM sale"),
        1,
        "lịch sử bơm giữ nguyên"
    );
}

/// dọn xong: người trên máy của trụ đã tắt bị xóa, cấu hình trụ không còn ở trạm; trụ khác không bị đụng
#[test]
fn a_disabled_pump_is_cleared_from_its_terminal_and_removed_locally() {
    let mut h = Harness::new(2);
    h.step();
    let other_before = h.devices.admin.device(&terminal(1));
    assert!(!h.devices.admin.device(&terminal(2)).people.is_empty());

    h.master.publish(vec![pump_change(2, false, 2)]);
    h.advance_secs(61);
    h.step();

    let cleared = h.devices.admin.device(&terminal(2));
    assert!(cleared.people.is_empty() && cleared.cards.is_empty() && cleared.faces.is_empty());
    assert_eq!(pump_rows(&h, "pump", "id", 2), 0);
    assert_eq!(pump_rows(&h, "sensor", "pump_id", 2), 0);
    assert_eq!(pump_rows(&h, "terminal", "pump_id", 2), 0);
    assert_eq!(
        h.count("SELECT count(*) FROM terminal_sync WHERE terminal_id = 'T2'"),
        0
    );
    assert_eq!(h.devices.admin.device(&terminal(1)), other_before);
    assert_eq!(pump_rows(&h, "pump", "id", 1), 1);
}

/// máy chấm công tắt: giữ cấu hình (còn địa chỉ để dọn), máy sống lại thì dọn tiếp
#[test]
fn cleanup_waits_for_an_offline_terminal() {
    let mut h = Harness::new(2);
    h.step();
    h.devices.admin.set_offline(&terminal(2), true);

    h.master.publish(vec![pump_change(2, false, 2)]);
    h.advance_secs(61);
    h.step();
    h.advance_secs(61);
    h.step();

    assert_eq!(
        h.service.running_pumps(),
        vec![PumpId(1)],
        "trụ vẫn bị dừng"
    );
    assert_eq!(
        pump_rows(&h, "pump", "id", 2),
        1,
        "chưa dọn được: giữ cấu hình"
    );
    assert_eq!(pump_rows(&h, "terminal", "pump_id", 2), 1);

    h.devices.admin.set_offline(&terminal(2), false);
    h.advance_secs(61);
    h.step();

    assert!(h.devices.admin.device(&terminal(2)).people.is_empty());
    assert_eq!(pump_rows(&h, "pump", "id", 2), 0);
}

/// bật lại khi dọn còn dở: hủy việc dọn, trụ chạy lại và máy nhận lại đủ người
#[test]
fn re_enabling_during_cleanup_pushes_everyone_again() {
    let mut h = Harness::new(2);
    h.step();
    let full = h.devices.admin.device(&terminal(2));
    // Máy tắt sau một lệnh: dọn được một người rồi dừng giữa chừng.
    h.devices.admin.set_offline_after(&terminal(2), 1);
    h.master.publish(vec![pump_change(2, false, 2)]);
    h.advance_secs(61);
    h.step();
    assert_eq!(pump_rows(&h, "pump", "id", 2), 1);
    assert_ne!(h.devices.admin.device(&terminal(2)), full, "đã xóa dở");

    h.devices.admin.set_offline(&terminal(2), false);
    h.master.publish(reactivated(2, 3));
    h.advance_secs(61);
    h.step();
    h.advance_secs(61);
    h.step();

    assert_eq!(h.service.running_pumps(), vec![PumpId(1), PumpId(2)]);
    assert_eq!(h.devices.admin.device(&terminal(2)), full);
}

/// máy chấm công của trụ đã tắt được lắp sang trụ mới trước khi dọn xong: KHÔNG xóa người trên máy đó nữa
#[test]
fn a_terminal_moved_to_another_pump_is_not_cleared() {
    let mut h = Harness::new(2);
    h.step();
    h.devices.admin.set_offline(&terminal(2), true);
    h.master.publish(vec![pump_change(2, false, 2)]);
    h.advance_secs(61);
    h.step();
    assert_eq!(pump_rows(&h, "terminal", "pump_id", 2), 1);

    // Trụ 3 mới dùng đúng địa chỉ máy của trụ 2.
    let mut moved = topology(3).split_off(6);
    for change in &mut moved {
        if let Change::Terminal(record) = change {
            record.host = "192.168.1.102".to_string();
        }
    }
    h.devices.admin.clear(); // bỏ các lệnh thử gửi lúc máy còn tắt
    h.master.publish(moved);
    h.devices.admin.set_offline(&terminal(2), false);
    h.advance_secs(61);
    h.step();
    h.advance_secs(61);
    h.step();

    assert_eq!(
        deleted_people(&h, 2),
        0,
        "không gửi lệnh xóa vào máy đã chuyển đi"
    );
    assert_eq!(pump_rows(&h, "pump", "id", 2), 0, "trụ cũ vẫn được gỡ");
    assert_eq!(pump_rows(&h, "terminal", "pump_id", 3), 1);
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

    h.master.publish(reactivated(2, 3));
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

/// bật lại sau khi đã dọn xong (máy đã bị gỡ khỏi trạm): người được đẩy lại ngay trong lượt đó, không dòng nào bị đánh lỗi
#[test]
fn re_enabling_after_cleanup_pushes_everyone_in_the_same_cycle() {
    let mut h = Harness::new(2);
    h.step();
    let full = h.devices.admin.device(&terminal(2));
    h.master.publish(vec![pump_change(2, false, 2)]);
    h.advance_secs(61);
    h.step();
    h.advance_secs(1);
    h.step(); // đường quản trị được dựng lại, không còn máy T2
    assert_eq!(pump_rows(&h, "terminal", "pump_id", 2), 0);

    h.master.publish(reactivated(2, 3));
    h.advance_secs(61);
    h.step();

    assert_eq!(
        h.count("SELECT count(*) FROM terminal_sync WHERE state IN ('dead', 'failed')"),
        0
    );
    assert_eq!(h.devices.admin.device(&terminal(2)), full);
}

/// người đã bị đánh `dead` được thử lại khi cấu hình máy chấm công được nạp lại (ví dụ sửa tài khoản máy trên admin)
#[test]
fn dead_rows_are_retried_when_the_terminal_is_loaded_again() {
    let mut h = Harness::new(2);
    h.devices.admin.set_rejecting(&terminal(2), true);
    h.step();
    let dead = "SELECT count(*) FROM terminal_sync WHERE terminal_id = 'T2' AND state = 'dead'";
    assert!(h.count(dead) > 0);

    h.devices.admin.set_rejecting(&terminal(2), false);
    let mut changed = reactivated(2, 2);
    for change in &mut changed {
        if let Change::Terminal(record) = change {
            record.username = "admin2".to_string();
        }
    }
    h.master.publish(changed);
    // Chu kỳ trước vừa lỗi nên bộ đồng bộ đang lùi lịch: chạy vài vòng cho nó thử lại rồi kéo cấu hình mới.
    for _ in 0..3 {
        h.advance_secs(61);
        h.step();
    }

    assert_eq!(
        h.strings("SELECT username FROM terminal WHERE id = 'T2'"),
        vec!["admin2"]
    );
    assert_eq!(h.count(dead), 0);
    assert!(!h.devices.admin.device(&terminal(2)).people.is_empty());
}
