//! Unit test của `pairing-fsm`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Test chưa viết có `#[ignore = "TODO: ..."]` và thân `panic!`: bỏ `ignore` mà quên viết thì test ĐỎ.
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

use super::*;
use station_core::{CredentialId, Method, PartyId, PartyKind, RejectReason, TimeMs};

fn make_driver(party_id: i64, cred_id: i64, method: Method) -> IdentifiedParty {
    IdentifiedParty {
        party_id: PartyId(party_id),
        kind: PartyKind::Driver,
        method,
        credential_id: CredentialId(cred_id),
    }
}

fn make_vehicle(party_id: i64, cred_id: i64) -> IdentifiedParty {
    IdentifiedParty {
        party_id: PartyId(party_id),
        kind: PartyKind::Vehicle,
        method: Method::Card,
        credential_id: CredentialId(cred_id),
    }
}

fn identified(party: &IdentifiedParty, at_ms: u64) -> Event {
    Event::Identified {
        party: party.clone(),
        at: TimeMs(at_ms),
    }
}

fn rejected(reason: RejectReason, at_ms: u64) -> Event {
    Event::Rejected {
        reason,
        at: TimeMs(at_ms),
    }
}

// ---- ghép cặp ----------------------------------------------------------------------------------

/// tài xế rồi xe trong 60 s thì sinh Authorize
#[test]
fn pairs_when_driver_then_vehicle_within_window() {
    // Given: FSM ở Idle
    let mut fsm = PairingFsm::new();
    let driver = make_driver(1, 101, Method::Card);
    let vehicle = make_vehicle(2, 202);

    // When: tài xế quẹt ở 10s, xe quẹt ở 40s (cách 30s <= 60s)
    let effects1 = fsm.handle(identified(&driver, 10_000));
    assert!(effects1.is_empty());
    assert_eq!(
        fsm.state(),
        &State::HaveDriver {
            driver: driver.clone(),
            since: TimeMs(10_000),
        }
    );

    let effects2 = fsm.handle(identified(&vehicle, 40_000));

    // Then: sinh Authorize và máy tự về Idle (Paired là kết quả, không phải trạng thái nằm yên)
    assert_eq!(effects2, vec![Effect::Authorize { driver, vehicle }]);
    assert_eq!(fsm.state(), &State::Idle);
}

/// xe rồi tài xế cũng ghép được
#[test]
fn pairs_when_vehicle_then_driver_within_window() {
    // Given: FSM ở Idle
    let mut fsm = PairingFsm::new();
    let driver = make_driver(1, 101, Method::Face);
    let vehicle = make_vehicle(2, 202);

    // When: xe quẹt trước ở 5s, tài xế quẹt sau ở 25s (cách 20s <= 60s)
    let effects1 = fsm.handle(identified(&vehicle, 5_000));
    assert!(effects1.is_empty());
    assert_eq!(
        fsm.state(),
        &State::HaveVehicle {
            vehicle: vehicle.clone(),
            since: TimeMs(5_000),
        }
    );

    let effects2 = fsm.handle(identified(&driver, 25_000));

    // Then: sinh Authorize và về Idle
    assert_eq!(effects2, vec![Effect::Authorize { driver, vehicle }]);
    assert_eq!(fsm.state(), &State::Idle);
}

/// ô được điền theo Person.kind, không theo cách xác thực
#[test]
fn driver_by_face_fingerprint_or_card_all_fill_driver_slot() {
    let methods = [Method::Face, Method::Fingerprint, Method::Card];

    for method in methods {
        // Given: FSM mới cho mỗi phương thức
        let mut fsm = PairingFsm::new();
        let driver = make_driver(10, 50, method);

        // When: tài xế xác thực bằng method tương ứng
        let effects = fsm.handle(identified(&driver, 1_000));

        // Then: đều lấp vào ô tài xế (HaveDriver)
        assert!(effects.is_empty());
        assert_eq!(
            fsm.state(),
            &State::HaveDriver {
                driver,
                since: TimeMs(1_000),
            },
            "Method {method:?} phải điền vào ô HaveDriver"
        );
    }
}

// ---- cửa sổ thời gian --------------------------------------------------------------------------

/// quá 60 s chưa đủ cặp thì hết hạn và xóa phiên
#[test]
fn expires_when_window_passes_without_pair() {
    // Given: tài xế quẹt ở 10s
    let mut fsm = PairingFsm::new();
    let driver = make_driver(1, 101, Method::Card);
    let _ = fsm.handle(identified(&driver, 10_000));

    // When: trôi qua 59.999s (t = 69_999) -> chưa hết hạn
    let effects_before = fsm.handle(Event::Tick(TimeMs(69_999)));
    assert!(effects_before.is_empty());
    assert!(matches!(fsm.state(), State::HaveDriver { .. }));

    // When: chạm mốc 60s (t = 70_000)
    let effects_after = fsm.handle(Event::Tick(TimeMs(70_000)));

    // Then: phiên bị xóa (về Idle) và sinh Effect::SessionExpired kèm bên đã chờ (tài xế)
    assert_eq!(fsm.state(), &State::Idle);
    assert_eq!(
        effects_after,
        vec![Effect::SessionExpired { waiting: driver }]
    );
}

/// xe tới trước rồi hết hạn cũng xóa phiên
#[test]
fn expires_when_vehicle_waits_too_long_for_driver() {
    let mut fsm = PairingFsm::new();
    let vehicle = make_vehicle(2, 202);
    let _ = fsm.handle(identified(&vehicle, 0));

    assert!(fsm.handle(Event::Tick(TimeMs(59_999))).is_empty());
    let effects = fsm.handle(Event::Tick(TimeMs(60_000)));

    // bên đã chờ là xe (để ghi nhật ký pair_expired đúng bên)
    assert_eq!(effects, vec![Effect::SessionExpired { waiting: vehicle }]);
    assert_eq!(fsm.state(), &State::Idle);
}

/// HỒI QUY: sự kiện quá hạn không được ghép dù chưa có Tick nào (FSM không phụ thuộc nhịp Tick)
#[test]
fn stale_event_without_tick_does_not_pair_and_starts_a_new_session() {
    // Given: tài xế quẹt ở 10s, rồi KHÔNG có Tick nào
    let mut fsm = PairingFsm::new();
    let driver = make_driver(1, 101, Method::Face);
    let vehicle = make_vehicle(2, 202);
    let _ = fsm.handle(identified(&driver, 10_000));

    // When: 10 phút sau mới có xe tới
    let effects = fsm.handle(identified(&vehicle, 610_000));

    // Then: KHÔNG ghép. Phiên cũ (tài xế) hết hạn, xe mở phiên mới
    assert_eq!(effects, vec![Effect::SessionExpired { waiting: driver }]);
    assert_eq!(
        fsm.state(),
        &State::HaveVehicle {
            vehicle,
            since: TimeMs(610_000),
        }
    );
}

/// kiểm biên của sự kiện: 59.999 s thì ghép, đúng 60 s thì quá hạn
#[test]
fn identified_event_is_stale_exactly_at_the_window_boundary() {
    let driver = make_driver(1, 101, Method::Card);
    let vehicle = make_vehicle(2, 202);

    // 69_999: còn trong cửa sổ -> ghép
    let mut fsm = PairingFsm::new();
    let _ = fsm.handle(identified(&driver, 10_000));
    let effects = fsm.handle(identified(&vehicle, 69_999));
    assert_eq!(
        effects,
        vec![Effect::Authorize {
            driver: driver.clone(),
            vehicle: vehicle.clone()
        }]
    );

    // 70_000: đúng bằng cửa sổ -> hết hạn, KHÔNG ghép
    let mut fsm = PairingFsm::new();
    let _ = fsm.handle(identified(&driver, 10_000));
    let effects = fsm.handle(identified(&vehicle, 70_000));
    assert_eq!(effects, vec![Effect::SessionExpired { waiting: driver }]);
    assert!(matches!(fsm.state(), State::HaveVehicle { .. }));
}

/// một lượt bị từ chối tới sau khi quá hạn cũng dọn phiên cũ, rồi mới báo
#[test]
fn rejected_after_window_expires_session_before_announcing() {
    let mut fsm = PairingFsm::new();
    let driver = make_driver(1, 101, Method::Card);
    let _ = fsm.handle(identified(&driver, 10_000));

    let effects = fsm.handle(rejected(RejectReason::Unknown, 100_000));

    // thứ tự: SessionExpired trước, rồi Effect của chính sự kiện
    assert_eq!(
        effects,
        vec![
            Effect::SessionExpired { waiting: driver },
            Effect::Announce(RejectReason::Unknown)
        ]
    );
    assert_eq!(fsm.state(), &State::Idle);
}

/// cửa sổ tùy chỉnh
#[test]
fn custom_window_is_respected() {
    let mut fsm = PairingFsm::with_window(DurationMs::from_secs(5));
    let driver = make_driver(1, 101, Method::Card);
    let _ = fsm.handle(identified(&driver, 0));

    assert!(fsm.handle(Event::Tick(TimeMs(4_999))).is_empty());
    assert_eq!(
        fsm.handle(Event::Tick(TimeMs(5_000))),
        vec![Effect::SessionExpired { waiting: driver }]
    );
}

/// cửa sổ 0 được nâng lên 1 ms để hai người cùng một mili giây vẫn ghép được
#[test]
fn zero_window_is_raised_to_one_ms_so_pairing_still_works() {
    let fsm = PairingFsm::with_window(DurationMs(0));
    assert_eq!(fsm.window(), DurationMs(1));

    let mut fsm = fsm;
    let driver = make_driver(1, 101, Method::Card);
    let vehicle = make_vehicle(2, 202);
    let _ = fsm.handle(identified(&driver, 5_000));
    let effects = fsm.handle(identified(&vehicle, 5_000));

    assert_eq!(effects, vec![Effect::Authorize { driver, vehicle }]);
}

/// ghi lại ràng buộc: sự kiện sớm hơn thời điểm bắt đầu phiên không bị coi là quá hạn (người gọi phải đưa sự kiện theo thứ tự)
#[test]
fn event_older_than_session_start_is_not_treated_as_stale() {
    let mut fsm = PairingFsm::new();
    let driver = make_driver(1, 101, Method::Card);
    let vehicle = make_vehicle(2, 202);
    let _ = fsm.handle(identified(&driver, 100_000));

    // xe có `at` SỚM hơn tài xế: khoảng cách tính bằng 0, không hết hạn, vẫn ghép
    let effects = fsm.handle(identified(&vehicle, 50_000));

    assert_eq!(effects, vec![Effect::Authorize { driver, vehicle }]);
}

// ---- từ chối -----------------------------------------------------------------------------------

/// Rejected không đổi trạng thái, sinh Effect báo từ chối
#[test]
fn rejected_event_keeps_state_and_announces() {
    // Given: Đang ở HaveDriver với tài xế đã quẹt ở 1s
    let mut fsm = PairingFsm::new();
    let driver = make_driver(1, 101, Method::Card);
    let _ = fsm.handle(identified(&driver, 1_000));

    // When: nhận sự kiện bị từ chối
    let effects = fsm.handle(rejected(RejectReason::Blocked, 2_000));

    // Then: Trạng thái không đổi, vẫn giữ tài xế đang chờ, sinh Announce(Blocked)
    assert_eq!(
        fsm.state(),
        &State::HaveDriver {
            driver,
            since: TimeMs(1_000),
        }
    );
    assert_eq!(effects, vec![Effect::Announce(RejectReason::Blocked)]);
}

/// bị từ chối khi chưa có ai chờ vẫn báo
#[test]
fn rejected_while_idle_announces_and_stays_idle() {
    let mut fsm = PairingFsm::new();

    let effects = fsm.handle(rejected(RejectReason::Unknown, 1_000));

    assert_eq!(effects, vec![Effect::Announce(RejectReason::Unknown)]);
    assert_eq!(fsm.state(), &State::Idle);
}

// ---- người cùng loại tới lần hai ---------------------------------------------------------------

/// quy tắc khi người cùng loại tới lần hai: thay thế và làm mới thời gian chờ
#[test]
fn second_party_of_same_kind_follows_slot_rule() {
    // Given: Tài xế 1 quẹt ở 1s
    let mut fsm = PairingFsm::new();
    let driver1 = make_driver(1, 101, Method::Card);
    let driver2 = make_driver(2, 102, Method::Face);
    let vehicle = make_vehicle(9, 909);

    let _ = fsm.handle(identified(&driver1, 1_000));

    // When: Tài xế 2 quẹt ở 10s (cùng loại tới lần hai)
    let effects = fsm.handle(identified(&driver2, 10_000));

    // Then: Thay thế tài xế 1 bằng tài xế 2, mốc since được cập nhật thành 10s
    assert!(effects.is_empty());
    assert_eq!(
        fsm.state(),
        &State::HaveDriver {
            driver: driver2.clone(),
            since: TimeMs(10_000),
        }
    );

    // Khi xe tới ở 20s: ghép với tài xế 2 (không phải tài xế 1)
    let effects_pair = fsm.handle(identified(&vehicle, 20_000));
    assert_eq!(
        effects_pair,
        vec![Effect::Authorize {
            driver: driver2,
            vehicle
        }]
    );
    assert_eq!(fsm.state(), &State::Idle);
}

/// người thay thế làm mới cả cửa sổ chờ
#[test]
fn replacing_party_refreshes_the_window() {
    let mut fsm = PairingFsm::new();
    let driver1 = make_driver(1, 101, Method::Card);
    let driver2 = make_driver(2, 102, Method::Card);
    let _ = fsm.handle(identified(&driver1, 0));
    let _ = fsm.handle(identified(&driver2, 50_000));

    // 100_000 cách tài xế 2 chỉ 50 s -> chưa hết hạn (nếu không làm mới thì đã quá 60 s tính từ tài xế 1)
    assert!(fsm.handle(Event::Tick(TimeMs(100_000))).is_empty());
    assert!(matches!(fsm.state(), State::HaveDriver { .. }));
}

// ---- Reset -------------------------------------------------------------------------------------

/// Reset đưa về Idle
#[test]
fn reset_clears_pending_session() {
    // Given: FSM đang ở HaveDriver
    let mut fsm = PairingFsm::new();
    let driver = make_driver(1, 101, Method::Card);
    let _ = fsm.handle(identified(&driver, 1_000));
    assert!(matches!(fsm.state(), State::HaveDriver { .. }));

    // When: Reset
    let effects = fsm.handle(Event::Reset);

    // Then: Trở về Idle, không có tác dụng phụ dư thừa
    assert!(effects.is_empty());
    assert_eq!(fsm.state(), &State::Idle);
}

/// Reset khi đang Idle không làm gì
#[test]
fn reset_while_idle_does_nothing() {
    let mut fsm = PairingFsm::new();

    let effects = fsm.handle(Event::Reset);

    assert!(effects.is_empty());
    assert_eq!(fsm.state(), &State::Idle);
}

// ---- Authorize đúng một lần, rồi sẵn sàng cho lượt kế ------------------------------------------

/// Paired chỉ sinh Authorize một lần
#[test]
fn paired_emits_authorize_exactly_once() {
    // Given: đã ghép cặp thành công
    let mut fsm = PairingFsm::new();
    let driver = make_driver(1, 101, Method::Card);
    let vehicle = make_vehicle(2, 202);
    let _ = fsm.handle(identified(&driver, 1_000));
    let effects_pair = fsm.handle(identified(&vehicle, 2_000));
    assert_eq!(
        effects_pair,
        vec![Effect::Authorize {
            driver: driver.clone(),
            vehicle
        }]
    );
    assert_eq!(fsm.state(), &State::Idle);

    // When: Tick, rồi một người mới tới
    let effects_tick = fsm.handle(Event::Tick(TimeMs(10_000)));
    let effects_next = fsm.handle(identified(&driver, 11_000));

    // Then: không sinh thêm Authorize nào; người mới chỉ mở phiên chờ mới
    assert!(effects_tick.is_empty());
    assert!(effects_next.is_empty());
    assert!(matches!(fsm.state(), State::HaveDriver { .. }));
}

/// sau khi ghép, lượt kế tiếp ghép được ngay mà không cần ai gửi Reset
#[test]
fn next_pair_works_right_after_a_pair_without_reset() {
    let mut fsm = PairingFsm::new();
    let (d1, v1) = (make_driver(1, 101, Method::Card), make_vehicle(2, 202));
    let (d2, v2) = (make_driver(3, 103, Method::Face), make_vehicle(4, 204));

    let _ = fsm.handle(identified(&d1, 1_000));
    let first = fsm.handle(identified(&v1, 2_000));
    let _ = fsm.handle(identified(&v2, 3_000));
    let second = fsm.handle(identified(&d2, 4_000));

    assert_eq!(
        first,
        vec![Effect::Authorize {
            driver: d1,
            vehicle: v1
        }]
    );
    assert_eq!(
        second,
        vec![Effect::Authorize {
            driver: d2,
            vehicle: v2
        }]
    );
}
