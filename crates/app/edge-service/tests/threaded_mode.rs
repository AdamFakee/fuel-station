//! Chế độ chạy thật: mỗi trụ một thread. Một bài khói: trọn một lần đổ xăng với các trụ chạy nền.
//!
//! Dùng đồng hồ giả nên thời gian của FSM do test tua; chỉ việc chờ các thread xử lý là thời gian thật (có hạn chờ 5 giây).

#[path = "common/harness.rs"]
mod harness;

use edge_service::topology_task::ExecutionMode;
use harness::{Harness, driver_face, people, topology, vehicle_card, wait_until};
use station_core::PumpId;
use station_ports::pump_driver::DriverCommand;

#[test]
fn a_full_fueling_cycle_works_with_a_thread_per_pump() {
    let mut changes = topology(2);
    changes.extend(people());
    let mut h = Harness::with_mode(changes, ExecutionMode::Threaded);

    // Dựng trụ: mỗi trụ chạy thread riêng và khóa bộ số lúc khởi động.
    h.step();
    assert_eq!(h.service.running_pumps(), vec![PumpId(1), PumpId(2)]);
    wait_until("cả hai trụ khóa bộ số", || {
        h.sim(1).control_commands().len() >= 2 && h.sim(2).control_commands().len() >= 2
    });

    // Quẹt ở trụ 1: thread của trụ 1 mở khóa; trụ 2 không bị ảnh hưởng.
    h.present(1, driver_face());
    h.present(1, vehicle_card());
    wait_until("trụ 1 mở khóa", || {
        h.sim(1)
            .control_commands()
            .contains(&DriverCommand::SetLimit(station_core::Ml(500_000)))
    });
    assert_eq!(
        h.sim(2).control_commands().len(),
        2,
        "trụ 2 không bị ảnh hưởng"
    );

    // Bơm: thread hỏi trạng thái theo đồng hồ giả, nên tua đồng hồ cho tới khi thấy.
    assert!(h.sim(1).pull_trigger());
    h.sim(1).dispense(4_000);
    wait_until("phiên sang pumping", || {
        h.advance_secs(1);
        h.last_session_state() == "pumping"
    });
    h.sim(1).release_trigger();
    wait_until("phiên hoàn tất", || {
        h.advance_secs(1);
        h.last_session_state() == "completed"
    });

    assert_eq!(h.count("SELECT pumped_ml FROM sale"), 4_000);

    // Dừng: các thread khóa trụ rồi thoát (không treo).
    h.service.shutdown();
    assert!(h.service.running_pumps().is_empty());
    let state = h.sim(1).snapshot();
    assert!(
        !state.allowed && state.remote_on,
        "đã khóa, điều khiển từ xa vẫn bật"
    );
}
