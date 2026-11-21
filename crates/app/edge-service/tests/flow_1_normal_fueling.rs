//! Luồng 1: mặt + thẻ xe, mở khóa, bơm, ghi giao dịch, khóa lại.
//!
//! Chạy `EdgeService` thật với DB SQLite thật; chỉ thiết bị (bộ số, máy chấm công, loa) và server là bản giả.
//! Hoạt ảnh luồng này: `docs/architecture.html`.

#[path = "common/harness.rs"]
mod harness;

use harness::{Harness, driver_face, vehicle_card};
use station_core::{DurationMs, Ml, PumpId};
use station_ports::announcer::Prompt;
use station_ports::pump_driver::DriverCommand;
use topology_planner::PumpActivity;

/// Từ lúc quẹt tới lúc khóa lại, từng bước đúng thứ tự và mọi thứ được ghi lại
#[test]
fn face_then_vehicle_card_unlocks_pumps_records_the_sale_and_locks_again() {
    let mut h = Harness::new(1);
    h.step(); // kéo cấu hình, dựng trụ 1: bộ số được khóa lúc khởi động
    assert_eq!(h.service.running_pumps(), vec![PumpId(1)]);
    assert_eq!(h.service.pump_activity(PumpId(1)), Some(PumpActivity::Idle));

    // 1) Tài xế quẹt mặt rồi xe quẹt thẻ: ghép cặp, mở khóa theo đúng thứ tự AllowOn, SetLimit (RemoteOn đã gửi một lần lúc nối bộ số).
    h.present(1, driver_face());
    h.present(1, vehicle_card());
    h.step();
    assert_eq!(
        h.sim(1).control_commands(),
        vec![
            DriverCommand::RemoteOn, // nối bộ số: bật điều khiển từ xa, một lần
            DriverCommand::AllowOff, // rồi khóa
            DriverCommand::AllowOn,
            DriverCommand::SetLimit(Ml(500_000)),
        ]
    );
    assert_eq!(h.last_session_state(), "ready");
    assert_eq!(
        h.service.pump_activity(PumpId(1)),
        Some(PumpActivity::Pumping),
        "đang mở khóa: chưa an toàn để dừng"
    );

    // 2) Bóp cò: lần hỏi trạng thái kế tiếp thấy đang bơm.
    assert!(h.sim(1).pull_trigger());
    h.sim(1).dispense(25_825);
    h.advance_secs(1);
    h.step();
    assert_eq!(h.last_session_state(), "pumping");

    // 3) Nhả cò: bơm xong, ghi giao dịch rồi khóa lại.
    h.sim(1).release_trigger();
    h.advance_secs(1);
    h.step();
    assert_eq!(h.last_session_state(), "completed");
    assert_eq!(h.count("SELECT count(*) FROM sale"), 1);
    assert_eq!(h.count("SELECT pumped_ml FROM sale"), 25_825);
    assert_eq!(
        h.count("SELECT seq FROM sale"),
        1,
        "số thứ tự lần bơm do bộ số báo"
    );
    assert_eq!(h.strings("SELECT driver_name FROM sale"), vec!["Tuấn"]);
    assert_eq!(
        h.strings("SELECT vehicle_name FROM sale"),
        vec!["Xe 51A-123.45"]
    );
    let tail = h.sim(1).control_commands();
    assert_eq!(
        tail.last(),
        Some(&DriverCommand::AllowOff),
        "hết phiên chỉ khóa van; không bao giờ tắt điều khiển từ xa"
    );
    let state = h.sim(1).snapshot();
    assert!(
        !state.allowed && state.remote_on,
        "van đóng, điều khiển từ xa vẫn bật"
    );
    assert_eq!(h.service.pump_activity(PumpId(1)), Some(PumpActivity::Idle));

    // 4) Thông báo cho tài xế: khóa lúc khởi động, sẵn sàng, rồi khóa lại.
    assert_eq!(
        h.devices.announcer.prompts_for(PumpId(1)),
        vec![Prompt::Locked, Prompt::Ready, Prompt::Locked]
    );

    // 5) Nhật ký xác thực: ghi trước khi hành động, đủ các mốc.
    assert_eq!(
        h.audit(),
        vec![
            "credential:accept:",
            "credential:accept:",
            "pair_formed::",
            "unlock_requested::",
            "unlock_ok::"
        ]
    );
    assert_eq!(
        h.strings("SELECT pump_name FROM fuel_session"),
        vec!["Trụ 1"],
        "phiên ghi lại trụ nào"
    );

    // 6) Outbox: giao dịch nằm sẵn trong hàng đợi, và vòng sau relay gửi đi.
    assert_eq!(
        h.strings("SELECT topic FROM outbox"),
        vec!["sale.completed"]
    );
    h.step();
    let sent = h.cloud.received();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].topic, "sale.completed");
    assert_eq!(sent[0].id, "sale:1:1"); // sale:<trụ>:<số thứ tự>
    assert_eq!(h.strings("SELECT status FROM outbox"), vec!["sent"]);
}

/// bộ số giả nhận đúng số lượng đã cài, không vượt (chống bơm quá hạn mức)
#[test]
fn the_pump_stops_at_the_configured_limit() {
    let mut h = Harness::new(1);
    h.step();
    h.present(1, driver_face());
    h.present(1, vehicle_card());
    h.step();

    assert!(h.sim(1).pull_trigger());
    h.sim(1).dispense(10_000_000); // bơm cực nhiều
    h.advance_secs(1);
    h.step();

    assert_eq!(
        h.sim(1).snapshot().dispensed,
        Ml(500_000),
        "dừng đúng lượng đã cài"
    );
    assert_eq!(h.last_session_state(), "completed");
    assert_eq!(h.count("SELECT pumped_ml FROM sale"), 500_000);
    let _ = DurationMs(0);
}

/// đổ ít xăng và nhả cò trước khi lần hỏi trạng thái kế tiếp thấy "đang bơm": giao dịch KHÔNG được mất
#[test]
fn a_short_fill_that_finishes_between_two_polls_is_still_recorded() {
    let mut h = Harness::new(1);
    h.step();
    h.present(1, driver_face());
    h.present(1, vehicle_card());
    h.step();

    assert!(h.sim(1).pull_trigger());
    h.sim(1).dispense(1_500);
    h.sim(1).release_trigger(); // xong ngay, chưa lần hỏi nào thấy `Pumping`
    h.advance_secs(1);
    h.step();

    assert_eq!(h.last_session_state(), "completed");
    assert_eq!(h.count("SELECT pumped_ml FROM sale"), 1_500);
    assert_eq!(
        h.service.pump_activity(PumpId(1)),
        Some(PumpActivity::Idle),
        "đã khóa lại"
    );
}
