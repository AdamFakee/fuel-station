//! Luồng 12: người vận hành bấm "đẩy lại dữ liệu" cho MỘT máy chấm công (máy mới thay, máy bị xóa sạch, máy thiếu người), và đẩy theo lô.

#[path = "common/harness.rs"]
mod harness;

use harness::{Harness, topology};
use station_core::{CredentialStatus, Method, PartyKind, PartyStatus, TerminalId};
use station_ports::master_data_source::Change;
use station_ports::terminal_admin::{TerminalAdmin, TerminalCommand};

fn t(id: &str) -> TerminalId {
    TerminalId::new(id)
}

/// Cấu hình máy T1 do server gửi lại, với số lần yêu cầu đẩy lại và phiên bản bản ghi.
fn terminal_one(resync_seq: u64, version: u64, password: &str) -> Vec<Change> {
    topology(1)
        .into_iter()
        .filter_map(|change| match change {
            Change::Terminal(mut record) => {
                record.resync_seq = resync_seq;
                record.version = version;
                record.password = station_core::Secret::new(password);
                Some(Change::Terminal(record))
            }
            _ => None,
        })
        .collect()
}

/// Chạy `secs` giây, mỗi nửa giây một vòng như dịch vụ thật.
fn run_for(h: &mut Harness, secs: u64) {
    for _ in 0..secs * 2 {
        h.advance_ms(500);
        h.step();
    }
}

fn drivers(count: i64) -> Vec<Change> {
    (0..count)
        .map(|n| {
            harness::party(harness::person(
                5_000 + n,
                PartyKind::Driver,
                &format!("NEW{n:04}"),
                "Người mới",
                PartyStatus::Active,
                None,
            ))
        })
        .collect()
}

fn new_people_on(h: &Harness, terminal: &str) -> usize {
    h.devices
        .admin
        .device(&t(terminal))
        .people
        .keys()
        .filter(|code| code.starts_with("NEW"))
        .count()
}

fn upserts(h: &Harness, terminal: &str, code: &str) -> usize {
    h.devices
        .admin
        .commands_for(&t(terminal))
        .iter()
        .filter(|command| {
            matches!(command, TerminalCommand::UpsertPerson { employee_no, .. } if employee_no == code)
        })
        .count()
}

/// Máy bị xóa sạch: bấm đẩy lại thì máy đó có đủ người, thẻ, mặt như trước; máy kia không bị gọi.
#[test]
fn a_resync_request_restores_a_wiped_terminal_and_leaves_the_others_alone() {
    let mut h = Harness::new(2);
    run_for(&mut h, 3);
    let before = h.devices.admin.device(&t("T1"));
    assert!(!before.people.is_empty());
    for code in before.people.keys() {
        h.devices
            .admin
            .apply(
                &t("T1"),
                &TerminalCommand::DeletePerson {
                    employee_no: code.clone(),
                },
            )
            .expect("xóa trên máy giả");
    }
    h.devices.admin.clear();

    h.master.publish(terminal_one(1, 2, "mat-khau"));
    run_for(&mut h, 62);

    assert_eq!(h.devices.admin.device(&t("T1")), before);
    assert!(h.devices.admin.commands_for(&t("T2")).is_empty());
}

/// Đẩy lại gồm cả lệnh xóa người đã bị cấm (máy có thể đang giữ họ).
#[test]
fn a_resync_also_deletes_people_who_are_no_longer_active() {
    let mut h = Harness::new(1);
    run_for(&mut h, 3);
    h.devices.admin.clear();

    h.master.publish(terminal_one(1, 2, "mat-khau"));
    run_for(&mut h, 62);

    assert!(
        h.devices
            .admin
            .commands_for(&t("T1"))
            .contains(&TerminalCommand::DeletePerson {
                employee_no: "BLK0001".to_string()
            })
    );
}

/// Cấu hình máy đổi (ví dụ mật khẩu) mà số yêu cầu không tăng thì KHÔNG đẩy lại toàn bộ.
#[test]
fn the_same_request_number_does_not_push_everyone_again() {
    let mut h = Harness::new(1);
    run_for(&mut h, 3);
    h.master.publish(terminal_one(1, 2, "mat-khau"));
    run_for(&mut h, 62);
    h.devices.admin.clear();

    h.master.publish(terminal_one(1, 3, "mat-khau-moi"));
    run_for(&mut h, 62);

    assert_eq!(upserts(&h, "T1", "DRV0001"), 0);
}

/// Bấm lần nữa (số tăng tiếp) thì đẩy lại lần nữa.
#[test]
fn every_new_request_pushes_everyone_again() {
    let mut h = Harness::new(1);
    run_for(&mut h, 3);
    h.master.publish(terminal_one(1, 2, "mat-khau"));
    run_for(&mut h, 62);
    h.devices.admin.clear();

    h.master.publish(terminal_one(2, 3, "mat-khau"));
    run_for(&mut h, 62);

    assert_eq!(upserts(&h, "T1", "DRV0001"), 1);
}

/// Trạm mới cài thấy máy lần đầu với số đã khác 0: mỗi người chỉ được đẩy một lần.
#[test]
fn a_terminal_seen_for_the_first_time_is_pushed_only_once() {
    let mut changes = topology(1);
    for change in &mut changes {
        if let Change::Terminal(record) = change {
            record.resync_seq = 5;
        }
    }
    changes.extend(harness::people());
    let mut h = Harness::with_changes(changes);

    run_for(&mut h, 130);

    assert_eq!(upserts(&h, "T1", "DRV0001"), 1);
}

/// Máy đang từ chối đăng nhập (đang bị hoãn 30 phút): sửa xong rồi bấm đẩy lại thì trạm thử ngay.
#[test]
fn a_resync_request_lifts_the_login_hold_of_that_terminal() {
    let mut h = Harness::new(1);
    h.devices.admin.set_unauthorized(&t("T1"), true);
    run_for(&mut h, 3);
    h.devices.admin.set_unauthorized(&t("T1"), false);

    h.master.publish(terminal_one(1, 2, "mat-khau"));
    run_for(&mut h, 62);

    assert!(
        h.devices
            .admin
            .device(&t("T1"))
            .people
            .contains_key("DRV0001")
    );
}

/// Đẩy theo lô: mỗi vòng tối đa 10 người cho một máy, vòng sau làm tiếp ngay, không đợi 60 giây.
#[test]
fn a_long_queue_is_pushed_ten_people_per_round() {
    let mut h = Harness::new(1);
    run_for(&mut h, 3);
    h.master.publish(drivers(25));

    h.advance_secs(61);
    h.step();
    assert_eq!(new_people_on(&h, "T1"), 10);

    h.advance_ms(500);
    h.step();
    assert_eq!(new_people_on(&h, "T1"), 20);

    h.advance_ms(500);
    h.step();
    assert_eq!(new_people_on(&h, "T1"), 25);
}

/// Máy mất kết nối với hàng chờ dài hơn một lô không chiếm lượt của máy khác.
#[test]
fn a_long_queue_on_an_offline_terminal_does_not_delay_the_others() {
    let mut h = Harness::new(2);
    run_for(&mut h, 3);
    h.devices.admin.set_offline(&t("T1"), true);
    h.master.publish(drivers(25));

    h.advance_secs(61);
    h.step();
    run_for(&mut h, 2);

    assert_eq!(new_people_on(&h, "T2"), 25);

    h.devices.admin.set_offline(&t("T1"), false);
    run_for(&mut h, 65);
    assert_eq!(new_people_on(&h, "T1"), 25);
}

/// Người đang chờ ảnh khuôn mặt (không gửi được lệnh nào) không chiếm chỗ trong lô.
#[test]
fn people_waiting_for_a_face_image_do_not_fill_the_round() {
    let mut h = Harness::new(1);
    run_for(&mut h, 3);
    let mut changes = Vec::new();
    for n in 0..15_i64 {
        let code = format!("FACE{n:04}");
        changes.push(harness::party(harness::person(
            4_000 + n,
            PartyKind::Driver,
            &code,
            "Chờ ảnh",
            PartyStatus::Active,
            None,
        )));
        changes.push(harness::credential(
            40_000 + n,
            4_000 + n,
            Method::Face,
            &code,
            CredentialStatus::Active,
            1,
        ));
    }
    changes.extend(drivers(1));
    h.master.publish(changes);

    h.advance_secs(61);
    h.step();

    assert_eq!(new_people_on(&h, "T1"), 1);
}
