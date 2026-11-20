//! Relay outbox: gửi lên cloud, lùi lịch khi lỗi tạm thời, bỏ cuộc khi bị từ chối, không làm hỏng việc bơm.

#[path = "common/harness.rs"]
mod harness;

use harness::Harness;
use station_core::ErrorKind;

/// cloud lỗi tạm thời thì lùi lịch tăng dần rồi gửi được; không mất, không gửi trùng
#[test]
fn transient_cloud_failures_are_retried_with_backoff_and_nothing_is_lost() {
    let mut h = Harness::new(1);
    h.complete_one_sale();
    h.cloud.fail_next(2, ErrorKind::Unavailable);

    h.step(); // lần 1 lỗi
    assert!(h.cloud.received().is_empty());
    assert_eq!(h.strings("SELECT status FROM outbox"), vec!["pending"]);
    assert_eq!(h.count("SELECT attempts FROM outbox"), 1);

    h.step(); // chưa đến hạn lùi lịch (5 giây): chưa thử
    assert_eq!(h.count("SELECT attempts FROM outbox"), 1);

    h.advance_secs(6);
    h.step(); // lần 2 lỗi, lùi lịch dài hơn (10 giây)
    assert_eq!(h.count("SELECT attempts FROM outbox"), 2);

    h.advance_secs(11);
    h.step(); // lần 3 thành công
    assert_eq!(h.cloud.received().len(), 1);
    assert_eq!(h.strings("SELECT status FROM outbox"), vec!["sent"]);

    h.advance_secs(3_600);
    h.step();
    assert_eq!(h.cloud.received().len(), 1, "đã gửi rồi thì không gửi lại");
}

/// cloud từ chối hẳn (dữ liệu sai): dòng thành `dead` ngay, không thử mãi; giữ lại để người vận hành xem
#[test]
fn a_rejection_from_the_cloud_makes_the_row_dead_immediately() {
    let mut h = Harness::new(1);
    h.complete_one_sale();
    h.cloud.fail_next(1, ErrorKind::Rejected);

    h.step();
    h.advance_secs(3_600);
    h.step();

    assert_eq!(h.strings("SELECT status FROM outbox"), vec!["dead"]);
    assert_eq!(h.count("SELECT attempts FROM outbox"), 1, "không thử lại");
    assert!(h.cloud.received().is_empty());
    assert_eq!(
        h.count("SELECT count(*) FROM sale"),
        1,
        "giao dịch vẫn nằm trong DB"
    );
}

/// cloud hỏng hoàn toàn không ảnh hưởng việc bơm: vẫn bơm được lần nữa trong lúc outbox đang chờ
#[test]
fn a_broken_cloud_does_not_disturb_fueling() {
    let mut h = Harness::new(1);
    h.cloud.fail_next(1_000, ErrorKind::Unavailable);

    h.complete_one_sale();
    h.complete_one_sale();

    assert_eq!(h.count("SELECT count(*) FROM sale"), 2);
    assert_eq!(
        h.count("SELECT count(*) FROM outbox WHERE status = 'pending'"),
        2,
        "cả hai giao dịch chờ gửi"
    );
}
