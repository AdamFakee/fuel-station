//! Test nhận sự kiện từ `alertStream`: tách multipart, lọc, loại trùng, và luồng nền tự nối lại.

use std::io::{Cursor, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use station_core::{Method, PortResult, TerminalId, TimeMs};
use station_ports::clock::Clock;
use station_ports::identity_source::{IdentityEvent, IdentitySource};

use super::ms;
use crate::alert_stream::{Dedup, MultipartReader, process_stream};
use crate::{HikvisionIdentitySource, StreamOpener};

struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> TimeMs {
        TimeMs(1_794_977_647_000)
    }
}

fn face_json(serial: u64, employee_no: &str) -> String {
    format!(
        r#"{{"dateTime":"2026-11-20T10:15:30+07:00","eventType":"AccessControllerEvent","AccessControllerEvent":{{"majorEventType":5,"subEventType":75,"serialNo":{serial},"employeeNoString":"{employee_no}"}}}}"#
    )
}

/// Một phần có `Content-Length`.
fn part(content_type: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "--MIME_boundary\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out.extend_from_slice(b"\r\n");
    out
}

fn stream_of(parts: &[Vec<u8>]) -> Vec<u8> {
    let mut out = parts.concat();
    out.extend_from_slice(b"--MIME_boundary--\r\n");
    out
}

fn run(bytes: Vec<u8>) -> Vec<IdentityEvent> {
    let mut events = Vec::new();
    let mut dedup = Dedup::new(16);
    process_stream(
        Cursor::new(bytes),
        &TerminalId::new("T1"),
        &FixedClock,
        &mut dedup,
        &mut |event| events.push(event),
    )
    .expect("đọc luồng");
    events
}

// ---- tách multipart --------------------------------------------------------------------------------

/// các phần có `Content-Length` (kể cả ảnh nhị phân chứa chuỗi giống dòng phân cách) được tách đúng
#[test]
fn splits_parts_by_content_length_even_when_the_body_looks_like_a_boundary() {
    let tricky = b"\xFF\xD8--MIME_boundary\r\nnot-a-boundary\xFF\xD9".to_vec();
    let bytes = stream_of(&[
        part("application/json", b"{\"a\":1}"),
        part("image/jpeg", &tricky),
    ]);
    let mut reader = MultipartReader::new(Cursor::new(bytes));

    let first = reader.next_part().expect("không lỗi").expect("phần 1");
    let second = reader.next_part().expect("không lỗi").expect("phần 2");
    let end = reader.next_part().expect("không lỗi");

    assert_eq!(
        (first.content_type.as_str(), first.body.as_slice()),
        ("application/json", &b"{\"a\":1}"[..])
    );
    assert_eq!(second.body, tricky);
    assert_eq!(end, None);
}

/// phần không có `Content-Length`: thân kéo dài đến dòng phân cách kế tiếp, và phần sau vẫn đọc được
#[test]
fn parts_without_content_length_end_at_the_next_boundary() {
    let raw = b"preamble\r\n--MIME_boundary\r\nContent-Type: application/json\r\n\r\n{\"n\":1}\r\n--MIME_boundary\r\nContent-Type: application/json\r\n\r\n{\"n\":2}\r\n--MIME_boundary--\r\n".to_vec();
    let mut reader = MultipartReader::new(Cursor::new(raw));

    let bodies: Vec<String> = std::iter::from_fn(|| reader.next_part().expect("không lỗi"))
        .map(|p| String::from_utf8(p.body).expect("utf8"))
        .collect();

    assert_eq!(bodies, vec![r#"{"n":1}"#, r#"{"n":2}"#]);
}

/// luồng bị cắt giữa chừng thì lỗi, không panic
#[test]
fn a_truncated_stream_is_an_error_not_a_panic() {
    let mut raw = part("application/json", b"0123456789");
    raw.truncate(raw.len() - 8); // cắt giữa thân
    let mut reader = MultipartReader::new(Cursor::new(raw));

    assert!(reader.next_part().is_err());
}

// ---- lọc và loại trùng -----------------------------------------------------------------------------

/// phát sự kiện xác thực, bỏ ảnh và XML, ghi giờ của ta (không phải giờ của máy)
#[test]
fn emits_identity_events_and_skips_pictures_and_xml() {
    let bytes = stream_of(&[
        part(
            "application/xml; charset=\"UTF-8\"",
            b"<EventNotificationAlert/>",
        ),
        part(
            "application/json; charset=\"UTF-8\"",
            face_json(1, "DRV0001").as_bytes(),
        ),
        part("image/pjpeg", b"\xFF\xD8\xFF"),
    ]);

    let events = run(bytes);

    assert_eq!(events.len(), 1);
    let event = &events[0];
    assert_eq!(event.terminal.as_str(), "T1");
    assert_eq!(event.credential.method, Method::Face);
    assert_eq!(event.credential.external_id, "DRV0001");
    assert_eq!(event.received_at, TimeMs(1_794_977_647_000), "giờ của ta");
    assert_eq!(event.terminal_serial, Some(1));
    assert_eq!(
        event.terminal_time.as_deref(),
        Some("2026-11-20T10:15:30+07:00")
    );
}

/// cùng serial không phát hai lần (alertStream và truy vấn bù có thể đưa cùng một sự kiện)
#[test]
fn deduplicates_event_seen_via_stream_and_backfill() {
    let bytes = stream_of(&[
        part("application/json", face_json(7, "DRV0001").as_bytes()),
        part("application/json", face_json(7, "DRV0001").as_bytes()),
        part("application/json", face_json(8, "DRV0002").as_bytes()),
    ]);

    let serials: Vec<Option<u64>> = run(bytes).into_iter().map(|e| e.terminal_serial).collect();

    assert_eq!(serials, vec![Some(7), Some(8)]);
}

/// bộ nhớ chống trùng có giới hạn: serial quá cũ bị quên
#[test]
fn dedup_forgets_the_oldest_serials_beyond_its_capacity() {
    let mut dedup = Dedup::new(2);

    assert!(dedup.first_time(1));
    assert!(dedup.first_time(2));
    assert!(dedup.first_time(3)); // đẩy serial 1 ra
    assert!(!dedup.first_time(3));
    assert!(dedup.first_time(1), "serial 1 đã bị quên");
}

/// sự kiện hỏng (thiếu mã số) và sự kiện không phải xác thực không làm dừng luồng
#[test]
fn bad_events_do_not_stop_the_stream() {
    let broken = r#"{"AccessControllerEvent":{"majorEventType":5,"subEventType":75,"serialNo":2}}"#;
    let door = r#"{"AccessControllerEvent":{"majorEventType":5,"subEventType":21,"serialNo":3}}"#;
    let bytes = stream_of(&[
        part("application/json", broken.as_bytes()),
        part("application/json", door.as_bytes()),
        part("application/json", b"khong phai json"),
        part("application/json", face_json(4, "DRV0004").as_bytes()),
    ]);

    let events = run(bytes);

    assert_eq!(events.len(), 1);
    assert_eq!(events[0].credential.external_id, "DRV0004");
}

// ---- luồng nền ------------------------------------------------------------------------------------------

/// Mở luồng: mỗi lần `open` trả cùng một nội dung (như máy gửi lại khi nối lại).
struct RepeatingOpener {
    bytes: Vec<u8>,
    opens: Arc<AtomicUsize>,
}

impl StreamOpener for RepeatingOpener {
    fn open(&self) -> PortResult<Box<dyn Read + Send>> {
        self.opens.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(Cursor::new(self.bytes.clone())))
    }
}

/// luồng đứt thì báo lỗi `Unavailable` một lần rồi tự nối lại; sự kiện đã thấy không phát lại sau khi nối
#[test]
fn identity_source_reports_disconnects_reconnects_and_does_not_repeat_events() {
    let opens = Arc::new(AtomicUsize::new(0));
    let opener = RepeatingOpener {
        bytes: stream_of(&[part("application/json", face_json(1, "DRV0001").as_bytes())]),
        opens: Arc::clone(&opens),
    };
    let mut source = HikvisionIdentitySource::start(
        TerminalId::new("T1"),
        Box::new(opener),
        Arc::new(FixedClock),
        ms(20),
    );

    let first = source
        .next_event(ms(2_000))
        .expect("không lỗi")
        .expect("có sự kiện");
    let disconnected = source
        .next_event(ms(2_000))
        .expect_err("luồng kết thúc là mất kết nối");
    // Sau khi nối lại, cùng nội dung được gửi lại nhưng đã thấy serial 1: không có sự kiện mới, chỉ có thêm báo lỗi đứt.
    let after_reconnect = source.next_event(ms(2_000));

    assert_eq!(first.credential.external_id, "DRV0001");
    assert!(disconnected.is_retryable());
    assert!(
        after_reconnect.is_err(),
        "lần nối lại cũng kết thúc: báo đứt, không phải sự kiện lặp"
    );
    assert!(opens.load(Ordering::SeqCst) >= 2, "đã tự nối lại");
}

/// không có gì mới trong thời gian chờ thì `Ok(None)`
#[test]
fn identity_source_returns_none_when_nothing_arrives() {
    struct SilentOpener;
    impl StreamOpener for SilentOpener {
        fn open(&self) -> PortResult<Box<dyn Read + Send>> {
            // Mở được nhưng báo lỗi ngay: nối lại sau 60 s, trong thời gian test không có gì thêm.
            Err(station_core::PortError::unavailable("chưa nối được"))
        }
    }
    let mut source = HikvisionIdentitySource::start(
        TerminalId::new("T1"),
        Box::new(SilentOpener),
        Arc::new(FixedClock),
        ms(60_000),
    );

    let first = source.next_event(ms(1_000));
    let second = source.next_event(ms(50)).expect("không lỗi");

    assert!(first.is_err(), "lỗi mở luồng được báo một lần");
    assert_eq!(second, None);
}

// ---- sự kiện cũ ------------------------------------------------------------------------------------

/// JSON mặt khớp với giờ máy cho trước
fn face_json_at(serial: u64, device_time: &str) -> String {
    format!(
        r#"{{"dateTime":"{device_time}","eventType":"AccessControllerEvent","AccessControllerEvent":{{"majorEventType":5,"subEventType":75,"serialNo":{serial},"employeeNoString":"DRV0001"}}}}"#
    )
}

/// máy gửi dồn các lần quẹt cũ khi ta nối luồng: quẹt cũ hơn 15 giây bị bỏ, quẹt mới vẫn nhận
#[test]
fn replayed_old_swipes_are_dropped_and_fresh_ones_are_kept() {
    // FixedClock = 2026-11-18T04:54:07Z = 11:54:07 giờ +07 = 12:54:07 giờ +08
    let bytes = stream_of(&[
        part(
            "application/json",
            face_json_at(1, "2026-11-18T12:41:10+08:00").as_bytes(),
        ), // cũ 13 phút
        part(
            "application/json",
            face_json_at(2, "2026-11-18T12:53:50+08:00").as_bytes(),
        ), // cũ 17 giây
        part(
            "application/json",
            face_json_at(3, "2026-11-18T12:53:55+08:00").as_bytes(),
        ), // cũ 12 giây
        part(
            "application/json",
            face_json_at(4, "2026-11-18T12:54:07+08:00").as_bytes(),
        ), // vừa xong
    ]);

    let serials: Vec<_> = run(bytes).into_iter().map(|e| e.terminal_serial).collect();

    assert_eq!(serials, vec![Some(3), Some(4)]);
}

/// múi giờ trên sự kiện được tính đúng: cùng một giờ ghi nhưng khác múi giờ thì cũ hay mới khác nhau
#[test]
fn the_time_zone_on_the_event_decides_whether_it_is_stale() {
    let bytes = stream_of(&[
        // 12:54:00 giờ +07 = 05:54:00Z, SAU thời điểm hiện tại (04:54:07Z): không cũ
        part(
            "application/json",
            face_json_at(1, "2026-11-18T12:54:00+07:00").as_bytes(),
        ),
        // 11:53:00 giờ +07 = 04:53:00Z, cũ 67 giây
        part(
            "application/json",
            face_json_at(2, "2026-11-18T11:53:00+07:00").as_bytes(),
        ),
    ]);

    let serials: Vec<_> = run(bytes).into_iter().map(|e| e.terminal_serial).collect();

    assert_eq!(serials, vec![Some(1)]);
}

/// không có giờ hoặc giờ không đọc được thì không kết luận là cũ (vẫn nhận)
#[test]
fn events_without_a_readable_time_are_not_treated_as_stale() {
    let no_time = r#"{"eventType":"AccessControllerEvent","AccessControllerEvent":{"majorEventType":5,"subEventType":75,"serialNo":9,"employeeNoString":"DRV0001"}}"#;
    let bytes = stream_of(&[
        part("application/json", no_time.as_bytes()),
        part(
            "application/json",
            face_json_at(10, "không-phải-giờ").as_bytes(),
        ),
    ]);

    assert_eq!(run(bytes).len(), 2);
}
