//! Unit test của `access-policy`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Test chưa viết có `#[ignore = "TODO: ..."]` và thân `panic!`: bỏ `ignore` mà quên viết thì test ĐỎ (không đạt giả).
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

use super::*;
use station_core::{
    CredentialId, CredentialStatus, Method, PartyId, PartyKind, PartyStatus, Person, RejectReason,
    Resolved, TimeMs,
};

/// Một người hợp lệ hoàn toàn: đang hoạt động, không giới hạn hiệu lực, credential còn dùng được.
fn active_driver() -> Resolved {
    Resolved {
        person: Person {
            id: PartyId(7),
            kind: PartyKind::Driver,
            code: "tuan".to_string(),
            name: "Tuấn".to_string(),
            status: PartyStatus::Active,
            valid_from: None,
            valid_to: None,
            allowed_here: true,
        },
        credential_id: CredentialId(70),
        method: Method::Face,
        credential_status: CredentialStatus::Active,
    }
}

/// Đặt khoảng hiệu lực `[from, to)` cho một người (đơn vị mili giây).
fn with_validity(mut r: Resolved, from: Option<u64>, to: Option<u64>) -> Resolved {
    r.person.valid_from = from.map(TimeMs);
    r.person.valid_to = to.map(TimeMs);
    r
}

fn verdict_of(r: Resolved, now_ms: u64) -> Verdict {
    check(Lookup::Found(r), TimeMs(now_ms))
}

// ---- chấp nhận ---------------------------------------------------------------------------------

/// còn hiệu lực, trong khoảng valid_from..valid_to
#[test]
fn accepts_active_person_inside_validity_window() {
    // Given: hiệu lực [1_000, 2_000)
    let resolved = with_validity(active_driver(), Some(1_000), Some(2_000));

    // When: kiểm ở giữa khoảng
    let verdict = verdict_of(resolved, 1_500);

    // Then: chấp nhận, mang đúng thông tin để đưa vào pairing-fsm
    assert_eq!(
        verdict,
        Verdict::Accept(IdentifiedParty {
            party_id: PartyId(7),
            kind: PartyKind::Driver,
            method: Method::Face,
            credential_id: CredentialId(70),
        })
    );
}

/// không giới hạn hiệu lực (None) thì luôn đúng hạn
#[test]
fn accepts_when_validity_bounds_are_unlimited() {
    let resolved = active_driver(); // valid_from = valid_to = None

    assert!(matches!(
        verdict_of(resolved.clone(), 0),
        Verdict::Accept(_)
    ));
    assert!(matches!(verdict_of(resolved, u64::MAX), Verdict::Accept(_)));
}

/// chấp nhận xe cũng mang đúng kind và cách xác thực
#[test]
fn accepts_a_vehicle_and_keeps_its_kind_and_method() {
    let mut resolved = active_driver();
    resolved.person.kind = PartyKind::Vehicle;
    resolved.method = Method::Card;

    let verdict = verdict_of(resolved, 1_000);

    match verdict {
        Verdict::Accept(party) => {
            assert_eq!(party.kind, PartyKind::Vehicle);
            assert_eq!(party.method, Method::Card);
        }
        Verdict::Reject(reason) => panic!("đáng lẽ chấp nhận, nhưng bị từ chối: {reason:?}"),
    }
}

// ---- không có, lỗi dữ liệu ---------------------------------------------------------------------

/// không có trong dữ liệu cục bộ
#[test]
fn rejects_unknown_credential() {
    let verdict = check(Lookup::NotFound, TimeMs(1_000));

    assert_eq!(verdict, Verdict::Reject(RejectReason::Unknown));
}

/// không đọc được dữ liệu thì từ chối, không cho qua
#[test]
fn rejects_on_directory_error_fail_closed() {
    let verdict = check(Lookup::Failed, TimeMs(1_000));

    assert_eq!(verdict, Verdict::Reject(RejectReason::DirectoryError));
}

// ---- phạm vi cửa hàng ----------------------------------------------------------------------------

/// xe không được phép đổ ở cửa hàng này
#[test]
fn rejects_vehicle_not_allowed_here() {
    let mut resolved = active_driver();
    resolved.person.allowed_here = false;

    let verdict = check(Lookup::Found(resolved), TimeMs(1_000));

    assert_eq!(verdict, Verdict::Reject(RejectReason::NotAllowedHere));
}

/// vừa hết hạn vừa sai cửa hàng: báo lý do hết hạn trước
#[test]
fn expiry_is_reported_before_scope() {
    let mut resolved = active_driver();
    resolved.person.allowed_here = false;
    resolved.person.valid_to = Some(TimeMs(500));

    let verdict = check(Lookup::Found(resolved), TimeMs(1_000));

    assert_eq!(verdict, Verdict::Reject(RejectReason::Expired));
}

// ---- trạng thái người và credential ------------------------------------------------------------

/// status blocked hoặc inactive
#[test]
fn rejects_blocked_or_inactive_person() {
    for status in [PartyStatus::Blocked, PartyStatus::Inactive] {
        // Given: người có trạng thái không cho phép
        let mut resolved = active_driver();
        resolved.person.status = status;

        // When / Then
        assert_eq!(
            verdict_of(resolved, 1_000),
            Verdict::Reject(RejectReason::Blocked),
            "status {status:?} phải bị từ chối với lý do Blocked"
        );
    }
}

/// credential đã thu hồi
#[test]
fn rejects_revoked_credential() {
    // Given: người hoạt động bình thường nhưng thẻ này đã bị thu hồi
    let mut resolved = active_driver();
    resolved.credential_status = CredentialStatus::Revoked;

    // When / Then: bị từ chối dù người vẫn hợp lệ (người đó chỉ được dùng credential khác)
    assert_eq!(
        verdict_of(resolved, 1_000),
        Verdict::Reject(RejectReason::Blocked)
    );
}

// ---- hiệu lực ----------------------------------------------------------------------------------

/// kiểm biên đúng mili giây
#[test]
fn rejects_expired_and_not_yet_valid_at_exact_boundaries() {
    // Given: hiệu lực nửa mở [1_000, 2_000)
    let resolved = with_validity(active_driver(), Some(1_000), Some(2_000));

    // Đầu khoảng: 999 chưa tới, 1_000 đã hợp lệ
    assert_eq!(
        verdict_of(resolved.clone(), 999),
        Verdict::Reject(RejectReason::NotYetValid)
    );
    assert!(matches!(
        verdict_of(resolved.clone(), 1_000),
        Verdict::Accept(_)
    ));

    // Cuối khoảng: 1_999 còn hợp lệ, 2_000 đã hết hạn
    assert!(matches!(
        verdict_of(resolved.clone(), 1_999),
        Verdict::Accept(_)
    ));
    assert_eq!(
        verdict_of(resolved, 2_000),
        Verdict::Reject(RejectReason::Expired)
    );
}

/// chỉ có valid_to thì không bị chặn ở phía đầu, và ngược lại
#[test]
fn one_sided_validity_only_limits_that_side() {
    let only_end = with_validity(active_driver(), None, Some(5_000));
    assert!(matches!(
        verdict_of(only_end.clone(), 0),
        Verdict::Accept(_)
    ));
    assert_eq!(
        verdict_of(only_end, 5_000),
        Verdict::Reject(RejectReason::Expired)
    );

    let only_start = with_validity(active_driver(), Some(5_000), None);
    assert_eq!(
        verdict_of(only_start.clone(), 4_999),
        Verdict::Reject(RejectReason::NotYetValid)
    );
    assert!(matches!(
        verdict_of(only_start, u64::MAX),
        Verdict::Accept(_)
    ));
}

// ---- thứ tự ưu tiên ----------------------------------------------------------------------------

/// nhiều luật cùng vi phạm: bị cấm được báo trước hết hạn (an toàn trước)
#[test]
fn blocked_takes_priority_over_expired() {
    let mut resolved = with_validity(active_driver(), Some(1_000), Some(2_000));
    resolved.person.status = PartyStatus::Blocked;

    // now = 9_999 vừa bị cấm vừa hết hạn
    assert_eq!(
        verdict_of(resolved, 9_999),
        Verdict::Reject(RejectReason::Blocked)
    );
}

/// credential thu hồi và người hết hạn cùng lúc: báo Blocked (luật credential đứng đầu)
#[test]
fn revoked_credential_takes_priority_over_expired_person() {
    let mut resolved = with_validity(active_driver(), None, Some(2_000));
    resolved.credential_status = CredentialStatus::Revoked;

    assert_eq!(
        verdict_of(resolved, 9_999),
        Verdict::Reject(RejectReason::Blocked)
    );
}

/// chưa tới hạn và (vô lý) đã quá hạn: NotYetValid đứng trước Expired
#[test]
fn not_yet_valid_is_reported_before_expired() {
    // from > to là cấu hình sai, nhưng thứ tự báo phải xác định, không phụ thuộc may rủi
    let resolved = with_validity(active_driver(), Some(5_000), Some(1_000));

    assert_eq!(
        verdict_of(resolved, 3_000),
        Verdict::Reject(RejectReason::NotYetValid)
    );
}
