//! Unit test của `pump-fsm`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `normal_flow_locked_to_pumping_to_locked`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

use super::*;
use station_core::{Ml, TimeMs};

/// Helper: đưa FSM vào trạng thái Ready với hạn mức cho trước
fn setup_ready_fsm(limit_ml: Ml, since: TimeMs) -> PumpFsm {
    let mut fsm = PumpFsm::new();
    fsm.handle(Event::Authorized {
        limit_ml,
        at: since,
    });
    fsm.handle(Event::Reply(DeviceReply::Ack(PumpCommand::AllowOn)));
    fsm.handle(Event::Reply(DeviceReply::Ack(PumpCommand::SetLimit(
        limit_ml,
    ))));
    fsm.handle(Event::Tick(since));
    fsm
}

/// đường chuẩn: mở khóa, bóp cò, bơm xong, khóa lại
#[test]
fn normal_flow_locked_to_pumping_to_locked() {
    // Given: FSM ở Locked
    let mut fsm = PumpFsm::new();
    assert_eq!(fsm.state(), &State::Locked);

    // 1. Nhận Authorized -> gửi AllowOn (RemoteOn đã gửi một lần lúc nối bộ số, không gửi lại mỗi phiên)
    let effects = fsm.handle(Event::Authorized {
        limit_ml: Ml(50_000),
        at: TimeMs(1_000),
    });
    assert_eq!(effects, vec![Effect::Send(PumpCommand::AllowOn)]);

    // 3. Nhận ACK AllowOn -> gửi SetLimit(50_000)
    let effects = fsm.handle(Event::Reply(DeviceReply::Ack(PumpCommand::AllowOn)));
    assert_eq!(
        effects,
        vec![Effect::Send(PumpCommand::SetLimit(Ml(50_000)))]
    );

    // 4. Nhận ACK SetLimit -> Ready + Announce(Ready)
    let effects = fsm.handle(Event::Reply(DeviceReply::Ack(PumpCommand::SetLimit(Ml(
        50_000,
    )))));
    assert_eq!(effects, vec![Effect::Announce(PromptKind::Ready)]);
    assert!(matches!(fsm.state(), State::Ready { .. }));

    // 5. Tài xế bóp cò: bộ số báo Pumping 5_000 ml
    let effects = fsm.handle(Event::Reply(DeviceReply::Status {
        state: DeviceStatus::Pumping,
        dispensed_ml: Ml(5_000),
        seq: 1,
    }));
    assert!(effects.is_empty());
    assert_eq!(
        fsm.state(),
        &State::Pumping {
            limit_ml: Ml(50_000),
            dispensed_ml: Ml(5_000),
        }
    );

    // 6. Bơm xong: bộ số báo Finished 48_000 ml -> Record(Completed) + AllowOff
    let effects = fsm.handle(Event::Reply(DeviceReply::Status {
        state: DeviceStatus::Finished,
        dispensed_ml: Ml(48_000),
        seq: 1,
    }));
    assert_eq!(
        effects,
        vec![
            Effect::Record(PumpOutcome::Completed {
                dispensed_ml: Ml(48_000),
                seq: 1,
            }),
            Effect::Send(PumpCommand::AllowOff),
        ]
    );
    assert_eq!(fsm.state(), &State::Locking(LockingStep::AwaitingAllowOff));

    // 7. Nhận ACK AllowOff -> về Locked an toàn + Announce(Idle). KHÔNG có RemoteOff: không có chế độ thủ công.
    let effects = fsm.handle(Event::Reply(DeviceReply::Ack(PumpCommand::AllowOff)));
    assert_eq!(effects, vec![Effect::Announce(PromptKind::Idle)]);
    assert_eq!(fsm.state(), &State::Locked);
}

/// nối bộ số: RemoteOn một lần, rồi khóa (AllowOff), rồi mới Locked
#[test]
fn connecting_turns_remote_on_once_then_locks_before_accepting_work() {
    let mut fsm = PumpFsm::new();

    // 1. Nối được bộ số: RemoteOn
    assert_eq!(fsm.startup(), vec![Effect::Send(PumpCommand::RemoteOn)]);
    assert_eq!(fsm.state(), &State::Connecting);

    // Chưa nhận việc khi đang nối
    let ignored = fsm.handle(Event::Authorized {
        limit_ml: Ml(1_000),
        at: TimeMs(1),
    });
    assert!(ignored.is_empty());
    assert_eq!(fsm.state(), &State::Connecting);

    // 2. ACK RemoteOn -> khóa (AllowOff)
    let effects = fsm.handle(Event::Reply(DeviceReply::Ack(PumpCommand::RemoteOn)));
    assert_eq!(effects, vec![Effect::Send(PumpCommand::AllowOff)]);
    assert_eq!(fsm.state(), &State::Locking(LockingStep::AwaitingAllowOff));

    // 3. ACK AllowOff -> Locked, sẵn sàng nhận việc
    fsm.handle(Event::Reply(DeviceReply::Ack(PumpCommand::AllowOff)));
    assert_eq!(fsm.state(), &State::Locked);
}

/// bộ số không nhận RemoteOn thì Faulted (không dám nhận việc); Retry làm lại từ đầu
#[test]
fn a_rejected_remote_on_faults_and_retry_reconnects() {
    let mut fsm = PumpFsm::new();
    let _ = fsm.startup();

    let effects = fsm.handle(Event::CommandRejected {
        cmd: PumpCommand::RemoteOn,
        reason: "bộ số chưa bật điều khiển từ xa (rf)".to_string(),
    });
    assert!(matches!(fsm.state(), State::Faulted { .. }));
    assert!(effects.iter().any(|e| matches!(e, Effect::Alert(_))));

    let retry = fsm.handle(Event::Retry);
    assert_eq!(retry, vec![Effect::Send(PumpCommand::RemoteOn)]);
    assert_eq!(fsm.state(), &State::Connecting);
}

/// mở khóa: 0x02 ON rồi 0x03, đúng thứ tự (RemoteOn không nằm trong chuỗi mở khóa)
#[test]
fn unlock_sends_allow_then_set_limit_in_order() {
    let mut fsm = PumpFsm::new();

    // 1. Bước 1: 0x02 ON (AllowOn)
    let e1 = fsm.handle(Event::Authorized {
        limit_ml: Ml(30_000),
        at: TimeMs(1_000),
    });
    assert_eq!(e1, vec![Effect::Send(PumpCommand::AllowOn)]);

    // 2. Bước 2: 0x03 (SetLimit)
    let e2 = fsm.handle(Event::Reply(DeviceReply::Ack(PumpCommand::AllowOn)));
    assert_eq!(e2, vec![Effect::Send(PumpCommand::SetLimit(Ml(30_000)))]);
}

/// 20 s chưa bóp cò thì nhắc một lần
#[test]
fn reminds_once_after_idle_prompt_without_trigger() {
    // Given: FSM ở Ready từ mốc 10_000 ms
    let mut fsm = setup_ready_fsm(Ml(40_000), TimeMs(10_000));

    // When: Trôi qua 19.999 ms (t = 29_999) -> chưa đủ 20s nhắc
    let e_before = fsm.handle(Event::Tick(TimeMs(29_999)));
    assert!(e_before.is_empty());

    // When: Chạm mốc 20s (t = 30_000)
    let e_remind = fsm.handle(Event::Tick(TimeMs(30_000)));

    // Then: Sinh Announce(RemindPrompt)
    assert_eq!(e_remind, vec![Effect::Announce(PromptKind::RemindPrompt)]);

    // When: Tick tiếp tục sau đó (t = 35_000) -> Không nhắc lại lần 2
    let e_after = fsm.handle(Event::Tick(TimeMs(35_000)));
    assert!(e_after.is_empty());
}

/// 60 s thì khóa và ghi timed_out
#[test]
fn locks_and_records_timed_out_when_ready_timeout_elapses() {
    // Given: FSM ở Ready từ mốc 10_000 ms
    let mut fsm = setup_ready_fsm(Ml(40_000), TimeMs(10_000));

    // When: Chạm mốc 60s (t = 70_000 ms) mà chưa bóp cò
    let effects = fsm.handle(Event::Tick(TimeMs(70_000)));

    // Then: Record(TimedOut), Announce(Timeout), Send(AllowOff), chuyển sang Locking
    assert_eq!(
        effects,
        vec![
            Effect::Record(PumpOutcome::TimedOut),
            Effect::Announce(PromptKind::Timeout),
            Effect::Send(PumpCommand::AllowOff),
        ]
    );
    assert_eq!(fsm.state(), &State::Locking(LockingStep::AwaitingAllowOff));
}

/// 0x03 bị từ chối thì hoàn nguyên 0x02 OFF
#[test]
fn reverts_with_allow_off_when_set_limit_rejected() {
    let mut fsm = PumpFsm::new();

    // Mở AllowOn thành công
    fsm.handle(Event::Authorized {
        limit_ml: Ml(20_000),
        at: TimeMs(1_000),
    });
    fsm.handle(Event::Reply(DeviceReply::Ack(PumpCommand::AllowOn)));

    // Lệnh SetLimit 0x03 bị từ chối (bộ số báo lỗi)
    let effects = fsm.handle(Event::CommandRejected {
        cmd: PumpCommand::SetLimit(Ml(20_000)),
        reason: "Hạn mức vượt quá cấu hình phần cứng".to_string(),
    });

    // BẮT BUỘC phải hoàn nguyên đóng van AllowOff (0x02 OFF) để chống chảy xăng!
    assert_eq!(
        effects,
        vec![
            Effect::Record(PumpOutcome::EnableFailed),
            Effect::Announce(PromptKind::Error),
            Effect::Send(PumpCommand::AllowOff),
        ]
    );
    assert_eq!(fsm.state(), &State::Locking(LockingStep::AwaitingAllowOff));
}

/// khóa sau mọi kết quả
#[test]
fn locks_after_every_result_including_failures() {
    // 1. Hủy khi đang Ready -> gửi AllowOff
    let mut fsm1 = setup_ready_fsm(Ml(10_000), TimeMs(1_000));
    let e1 = fsm1.handle(Event::Cancel);
    assert!(e1.contains(&Effect::Send(PumpCommand::AllowOff)));

    // 2. Hủy khi đang Pumping -> gửi AllowOff
    let mut fsm2 = setup_ready_fsm(Ml(10_000), TimeMs(1_000));
    fsm2.handle(Event::Reply(DeviceReply::Status {
        state: DeviceStatus::Pumping,
        dispensed_ml: Ml(2_000),
        seq: 1,
    }));
    let e2 = fsm2.handle(Event::Cancel);
    assert!(e2.contains(&Effect::Send(PumpCommand::AllowOff)));

    // 3. Quá hạn 60s khi đang Ready -> gửi AllowOff
    let mut fsm3 = setup_ready_fsm(Ml(10_000), TimeMs(1_000));
    let e3 = fsm3.handle(Event::Tick(TimeMs(61_000)));
    assert!(e3.contains(&Effect::Send(PumpCommand::AllowOff)));
}

/// bơm ngoài hệ thống: khóa ngay và cảnh báo
#[test]
fn takes_back_control_and_alerts_when_pumping_while_locked() {
    let mut fsm = PumpFsm::new();
    assert_eq!(fsm.state(), &State::Locked);

    // Khi đang Locked mà bộ số báo Pumping (có người bơm thủ công hoặc chạm mạch van)
    let effects = fsm.handle(Event::Reply(DeviceReply::Status {
        state: DeviceStatus::Pumping,
        dispensed_ml: Ml(500),
        seq: 99,
    }));

    // Phải Alert và khóa van AllowOff ngay lập tức!
    assert!(effects.iter().any(|e| matches!(e, Effect::Alert(_))));
    assert!(effects.contains(&Effect::Send(PumpCommand::AllowOff)));
    assert_eq!(fsm.state(), &State::Locking(LockingStep::AwaitingAllowOff));
}

/// khóa không được thì FAULTED, chờ Retry
#[test]
fn enters_faulted_when_lock_fails_and_waits_for_retry() {
    let mut fsm = setup_ready_fsm(Ml(10_000), TimeMs(1_000));

    // Huỷ -> chuyển sang Locking
    fsm.handle(Event::Cancel);
    assert_eq!(fsm.state(), &State::Locking(LockingStep::AwaitingAllowOff));

    // Lệnh khóa van 0x02 OFF bị kẹt hoặc đứt cáp RS-485
    let effects = fsm.handle(Event::CommandRejected {
        cmd: PumpCommand::AllowOff,
        reason: "Kẹt cơ khí van".to_string(),
    });

    // Chuyển sang FAULTED và hú còi Alert!
    assert!(matches!(fsm.state(), State::Faulted { .. }));
    assert!(effects.iter().any(|e| matches!(e, Effect::Alert(_))));

    // Khi đang Faulted, nhận Authorized mới sẽ bị từ chối
    let e_reject = fsm.handle(Event::Authorized {
        limit_ml: Ml(5_000),
        at: TimeMs(2_000),
    });
    assert_eq!(e_reject, vec![Effect::Announce(PromptKind::Error)]);

    // Nhận lệnh can thiệp Retry -> làm lại từ đầu: RemoteOn (idempotent), ACK thì khóa AllowOff
    let e_retry = fsm.handle(Event::Retry);
    assert_eq!(e_retry, vec![Effect::Send(PumpCommand::RemoteOn)]);
    assert_eq!(fsm.state(), &State::Connecting);
    let e_lock = fsm.handle(Event::Reply(DeviceReply::Ack(PumpCommand::RemoteOn)));
    assert_eq!(e_lock, vec![Effect::Send(PumpCommand::AllowOff)]);
    assert_eq!(fsm.state(), &State::Locking(LockingStep::AwaitingAllowOff));
}

/// khởi động: bật điều khiển từ xa trước, rồi khóa, chưa nhận việc cho tới khi khóa xong
#[test]
fn locks_on_startup_before_accepting_work() {
    let mut fsm = PumpFsm::new();

    let effects = fsm.startup();

    assert_eq!(effects, vec![Effect::Send(PumpCommand::RemoteOn)]);
    assert_eq!(fsm.state(), &State::Connecting);
}
