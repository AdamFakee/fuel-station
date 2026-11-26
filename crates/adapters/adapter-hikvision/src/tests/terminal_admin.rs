//! Test quản trị máy chấm công: dựng đúng yêu cầu ISAPI và phân loại phản hồi.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::{Value, json};
use station_core::{DurationMs, ErrorKind, PortResult, TerminalId, TimeMs};
use station_ports::master_data_source::FaceSource;
use station_ports::terminal_admin::{TerminalAdmin, TerminalCommand};

use super::{FakeHttp, unavailable};
use crate::terminal_admin::local_time;
use crate::{Body, HikvisionTerminalAdmin, Http, HttpMethod, ImageFetcher};

struct FixedImage;

impl ImageFetcher for FixedImage {
    fn fetch(&self, source: &FaceSource) -> PortResult<Vec<u8>> {
        match source {
            FaceSource::Bytes(bytes) => Ok(bytes.clone()),
            FaceSource::Url(_) => Ok(vec![0xFF, 0xD8, 0xAA, 0xBB, 0xFF, 0xD9]),
        }
    }
}

fn admin_with(http: &Arc<FakeHttp>) -> HikvisionTerminalAdmin {
    let mut terminals: HashMap<TerminalId, Arc<dyn Http>> = HashMap::new();
    terminals.insert(TerminalId::new("T1"), Arc::clone(http) as Arc<dyn Http>);
    HikvisionTerminalAdmin::new(terminals, Arc::new(FixedImage), 420)
}

fn t1() -> TerminalId {
    TerminalId::new("T1")
}

/// Thân JSON của một yêu cầu.
fn json_body(http: &FakeHttp, index: usize) -> Value {
    match http.request(index).body {
        Body::Bytes { data, .. } => serde_json::from_slice(&data).expect("JSON"),
        Body::Empty | Body::Paced { .. } => panic!("không phải thân JSON"),
    }
}

// ---- dựng yêu cầu ------------------------------------------------------------------------------------

/// thêm hoặc sửa người: PUT UserInfo/SetUp, hiệu lực theo giờ của máy
#[test]
fn upsert_person_puts_user_info_with_the_validity_in_device_local_time() {
    let http = Arc::new(FakeHttp::default());
    let command = TerminalCommand::UpsertPerson {
        employee_no: "DRV0007".to_string(),
        name: "Nguyễn Văn An".to_string(),
        valid_from: Some(TimeMs(1_794_977_647_000)), // 2026-11-18 04:54:07 UTC = 11:54:07 giờ +07
        valid_to: None,
    };

    admin_with(&http).apply(&t1(), &command).expect("không lỗi");

    let request = http.request(0);
    assert_eq!(request.method, HttpMethod::Put);
    assert_eq!(
        request.path,
        "/ISAPI/AccessControl/UserInfo/SetUp?format=json"
    );
    assert_eq!(
        json_body(&http, 0),
        json!({"UserInfo": {
            "employeeNo": "DRV0007", "name": "Nguyễn Văn An", "userType": "normal",
            "Valid": {"enable": true, "beginTime": "2026-11-18T11:54:07", "endTime": "2037-12-31T23:59:59"},
            "doorRight": "1", "RightPlan": [{"doorNo": 1, "planTemplateNo": "1"}]
        }})
    );
}

/// không giới hạn hiệu lực thì tắt kiểm tra hiệu lực (vĩnh viễn)
#[test]
fn a_person_without_validity_limits_is_permanent() {
    let http = Arc::new(FakeHttp::default());
    let command = TerminalCommand::UpsertPerson {
        employee_no: "VEH0001".to_string(),
        name: "Xe 1".to_string(),
        valid_from: None,
        valid_to: None,
    };

    admin_with(&http).apply(&t1(), &command).expect("không lỗi");

    assert_eq!(
        json_body(&http, 0)["UserInfo"]["Valid"]["enable"],
        json!(false)
    );
    // Máy thật từ chối mốc bắt đầu 1970 (HTTP 400 badJsonContent); mốc mặc định phải từ năm 2000.
    assert_eq!(
        json_body(&http, 0)["UserInfo"]["Valid"]["beginTime"],
        json!("2000-01-01T00:00:00")
    );
}

/// thẻ: PUT CardInfo/SetUp gắn với mã nhân viên
#[test]
fn upsert_card_puts_card_info_linked_to_the_employee() {
    let http = Arc::new(FakeHttp::default());

    admin_with(&http)
        .apply(
            &t1(),
            &TerminalCommand::UpsertCard {
                employee_no: "DRV0007".to_string(),
                card_no: "1000079190".to_string(),
            },
        )
        .expect("không lỗi");

    assert_eq!(
        http.request(0).path,
        "/ISAPI/AccessControl/CardInfo/SetUp?format=json"
    );
    assert_eq!(
        json_body(&http, 0),
        json!({"CardInfo": {"employeeNo": "DRV0007", "cardNo": "1000079190", "cardType": "normalCard"}})
    );
}

/// xóa hết thẻ của người: PUT CardInfo/SetUp với `deleteCard: true` và `employeeNo`, KHÔNG có `cardNo` (tài liệu ISAPI A.40), thời gian chờ 60 giây
#[test]
fn delete_all_cards_puts_card_setup_with_delete_card_and_no_card_number() {
    let http = Arc::new(FakeHttp::default());

    admin_with(&http)
        .apply(
            &t1(),
            &TerminalCommand::DeleteAllCards {
                employee_no: "DRV0007".to_string(),
            },
        )
        .expect("không lỗi");

    let request = http.request(0);
    assert_eq!(
        request.path,
        "/ISAPI/AccessControl/CardInfo/SetUp?format=json"
    );
    assert_eq!(request.timeout, DurationMs(60_000));
    assert_eq!(
        json_body(&http, 0),
        json!({"CardInfo": {"employeeNo": "DRV0007", "deleteCard": true}})
    );
}

/// xóa dùng PUT với thời gian chờ 60 giây; lệnh thường 15 giây
#[test]
fn delete_card_uses_put_with_long_timeout() {
    let http = Arc::new(FakeHttp::default());
    let admin = admin_with(&http);

    admin
        .apply(
            &t1(),
            &TerminalCommand::DeleteCard {
                card_no: "0001".to_string(),
            },
        )
        .expect("không lỗi");
    admin
        .apply(
            &t1(),
            &TerminalCommand::DeletePerson {
                employee_no: "DRV0007".to_string(),
            },
        )
        .expect("không lỗi");
    admin
        .apply(
            &t1(),
            &TerminalCommand::DeleteFace {
                employee_no: "DRV0007".to_string(),
            },
        )
        .expect("không lỗi");
    admin
        .apply(
            &t1(),
            &TerminalCommand::UpsertCard {
                employee_no: "x".to_string(),
                card_no: "y".to_string(),
            },
        )
        .expect("không lỗi");

    let requests: Vec<_> = (0..4).map(|i| http.request(i)).collect();
    assert!(requests.iter().all(|r| r.method == HttpMethod::Put));
    assert_eq!(
        requests[0].path,
        "/ISAPI/AccessControl/CardInfo/Delete?format=json"
    );
    assert_eq!(
        requests[1].path,
        "/ISAPI/AccessControl/UserInfo/Delete?format=json"
    );
    assert_eq!(
        requests[2].path,
        "/ISAPI/Intelligent/FDLib/FDSearch/Delete?format=json&FDID=1&faceLibType=blackFD"
    );
    assert_eq!(
        requests[..3]
            .iter()
            .map(|r| r.timeout.0)
            .collect::<Vec<_>>(),
        vec![60_000; 3]
    );
    assert_eq!(requests[3].timeout.0, 15_000);
    assert_eq!(
        json_body(&http, 0),
        json!({"CardInfoDelCond": {"CardNoList": [{"cardNo": "0001"}]}})
    );
    assert_eq!(
        json_body(&http, 1),
        json!({"UserInfoDelCond": {"EmployeeNoList": [{"employeeNo": "DRV0007"}]}})
    );
    assert_eq!(json_body(&http, 2), json!({"FPID": [{"value": "DRV0007"}]}));
}

/// mặt: multipart gồm phần JSON (FPID = mã nhân viên) và phần ảnh JPEG nguyên vẹn
#[test]
fn upsert_face_sends_multipart_with_record_and_jpeg() {
    let http = Arc::new(FakeHttp::default());
    let command = TerminalCommand::UpsertFace {
        employee_no: "DRV0007".to_string(),
        image: FaceSource::Url("http://server/face/DRV0007.jpg".to_string()),
    };

    admin_with(&http).apply(&t1(), &command).expect("không lỗi");

    let request = http.request(0);
    assert_eq!(request.path, "/ISAPI/Intelligent/FDLib/FDSetUp?format=json");
    let Body::Bytes { content_type, data } = request.body else {
        panic!("phải là thân có sẵn");
    };
    assert!(content_type.starts_with("multipart/form-data; boundary="));
    let boundary = content_type.split("boundary=").nth(1).expect("boundary");
    let text = String::from_utf8_lossy(&data).into_owned();
    assert!(text.starts_with(&format!("--{boundary}\r\n")));
    assert!(text.contains(r#"name="FaceDataRecord""#) && text.contains(r#""FPID":"DRV0007""#));
    assert!(text.contains(r#"name="FaceImage""#) && text.contains("Content-Type: image/jpeg"));
    assert!(text.trim_end().ends_with(&format!("--{boundary}--")));
    assert!(
        data.windows(6)
            .any(|w| w == [0xFF, 0xD8, 0xAA, 0xBB, 0xFF, 0xD9]),
        "ảnh nguyên vẹn trong thân"
    );
}

// ---- phân loại phản hồi -----------------------------------------------------------------------------

fn apply_with(status: u16, body: &str) -> PortResult<()> {
    let http = Arc::new(FakeHttp::default());
    http.queue_status(status, body);
    admin_with(&http).apply(
        &t1(),
        &TerminalCommand::DeleteCard {
            card_no: "1".to_string(),
        },
    )
}

/// thành công theo HTTP và theo `statusCode`
#[test]
fn http_200_with_status_code_1_is_success() {
    apply_with(200, r#"{"statusCode":1,"statusString":"OK"}"#).expect("thành công");
    apply_with(200, "").expect("thân rỗng vẫn là thành công theo HTTP");
}

/// 5xx tạm thời thử lại được; 4xx và `statusCode` khác 1 là từ chối (thử lại cũng vô ích); 401 và 403 là sai tài khoản (lỗi cả máy)
#[test]
fn server_errors_are_retryable_and_client_errors_are_rejections() {
    let server = apply_with(503, "").expect_err("5xx");
    let client = apply_with(400, "").expect_err("4xx");
    let unauthorized = apply_with(401, "").expect_err("sai tài khoản");
    let device = apply_with(
        200,
        r#"{"statusCode":4,"statusString":"Invalid Operation"}"#,
    )
    .expect_err("máy báo lỗi");

    assert!(server.is_retryable());
    assert_eq!(client.kind(), ErrorKind::Rejected);
    assert_eq!(unauthorized.kind(), ErrorKind::Unauthorized);
    assert!(!unauthorized.is_retryable());
    assert_eq!(device.kind(), ErrorKind::Rejected);
    assert!(device.message().contains("Invalid Operation"));
}

/// máy không nhận ảnh: thông báo nói rõ lý do và KHÔNG chứa dữ liệu ảnh (trước đây in cả mảng byte, không đọc nổi)
#[test]
fn a_rejected_face_is_explained_without_dumping_the_image() {
    let http = Arc::new(FakeHttp::default());
    http.queue_status(
        400,
        r#"{"statusCode":6,"subStatusCode":"SubpicAnalysisModelingError","errorMsg":"saveFacePic"}"#,
    );
    let command = TerminalCommand::UpsertFace {
        employee_no: "DRV0007".to_string(),
        image: FaceSource::Bytes(vec![0xAB; 20_000]),
    };

    let error = admin_with(&http)
        .apply(&t1(), &command)
        .expect_err("máy từ chối ảnh");

    assert_eq!(error.kind(), ErrorKind::Rejected);
    let message = error.message();
    assert!(message.contains("DRV0007") && message.contains("Bytes(20000 byte)"));
    assert!(message.contains("SubpicAnalysisModelingError"));
    assert!(message.contains("không dựng được khuôn mặt"));
    assert!(message.len() < 500, "thông báo dài {}", message.len());
}

/// 401 và 403 đều là từ chối tài khoản: người gọi phải dừng với cả máy, không thử từng lệnh
#[test]
fn unauthorized_and_forbidden_are_account_level_errors() {
    for status in [401, 403] {
        let error = apply_with(status, "").expect_err("từ chối tài khoản");
        assert_eq!(error.kind(), ErrorKind::Unauthorized, "HTTP {status}");
    }
    // 404 và 400 vẫn chỉ là lệnh bị từ chối
    assert_eq!(
        apply_with(404, "").expect_err("lệnh sai").kind(),
        ErrorKind::Rejected
    );
}

/// lỗi truyền (mất kết nối, hết giờ) đi thẳng lên, không bị đổi loại
#[test]
fn transport_failures_pass_through() {
    let http = Arc::new(FakeHttp::default());
    http.queue(Err(unavailable()));

    let error = admin_with(&http)
        .apply(
            &t1(),
            &TerminalCommand::DeletePerson {
                employee_no: "x".to_string(),
            },
        )
        .expect_err("mất kết nối");

    assert!(error.is_retryable());
}

/// máy chưa nạp thì `Unavailable` (thử lại được), không gửi gì
#[test]
fn an_unknown_terminal_is_unavailable_and_nothing_is_sent() {
    let http = Arc::new(FakeHttp::default());

    let error = admin_with(&http)
        .apply(
            &TerminalId::new("T9"),
            &TerminalCommand::DeletePerson {
                employee_no: "x".to_string(),
            },
        )
        .expect_err("không có máy");

    assert_eq!(error.kind(), ErrorKind::Unavailable);
    assert!(http.calls().is_empty());
}

// ---- giờ địa phương ----------------------------------------------------------------------------------

/// đổi mili giây Unix sang giờ địa phương của máy (đúng múi giờ, năm nhuận, ngày đầu năm)
#[test]
fn local_time_formats_with_timezone_offset() {
    assert_eq!(local_time(TimeMs(0), 0), "1970-01-01T00:00:00");
    assert_eq!(local_time(TimeMs(0), 420), "1970-01-01T07:00:00");
    assert_eq!(
        local_time(TimeMs(1_794_977_647_000), 420),
        "2026-11-18T11:54:07"
    );
    assert_eq!(
        local_time(TimeMs(1_794_977_647_000), 0),
        "2026-11-18T04:54:07"
    );
    // 2024-02-29 00:00:00 UTC (năm nhuận)
    assert_eq!(
        local_time(TimeMs(1_709_164_800_000), 0),
        "2024-02-29T00:00:00"
    );
    // Qua nửa đêm khi cộng múi giờ: 2026-12-31 20:00 UTC là 2027-01-01 03:00 giờ +07
    assert_eq!(
        local_time(TimeMs(1_798_747_200_000), 420),
        "2027-01-01T03:00:00"
    );
}

// ---- ảnh mặt từ tệp trên đĩa (công cụ dev) ----------------------------------------------------------

/// URL `file:` được đổi đúng sang đường dẫn: kiểu Windows và kiểu Unix
#[test]
fn file_urls_map_to_local_paths() {
    use crate::terminal_admin::local_path;
    use std::path::PathBuf;

    assert_eq!(
        local_path("file:C:\\anh\\tuan.jpg"),
        PathBuf::from("C:\\anh\\tuan.jpg")
    );
    assert_eq!(
        local_path("file:///C:/anh/tuan.jpg"),
        PathBuf::from("C:/anh/tuan.jpg")
    );
    assert_eq!(
        local_path("file:/home/anh/tuan.jpg"),
        PathBuf::from("/home/anh/tuan.jpg")
    );
}

/// đọc ảnh từ tệp; tệp không có hoặc rỗng thì báo lỗi rõ ràng
#[test]
fn local_images_are_read_from_disk_and_bad_files_are_reported() {
    use crate::UreqImageFetcher;

    let dir = std::env::temp_dir().join(format!("hik-img-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tạo thư mục");
    let good = dir.join("tuan.jpg");
    let empty = dir.join("rong.jpg");
    std::fs::write(&good, [0xFF, 0xD8, 0x01, 0x02, 0xFF, 0xD9]).expect("ghi");
    std::fs::write(&empty, []).expect("ghi");
    let fetcher = UreqImageFetcher;

    let data = fetcher
        .fetch(&FaceSource::Url(format!("file:{}", good.display())))
        .expect("đọc được");
    let missing = fetcher
        .fetch(&FaceSource::Url(format!(
            "file:{}",
            dir.join("khong-co.jpg").display()
        )))
        .expect_err("không có tệp");
    let blank = fetcher
        .fetch(&FaceSource::Url(format!("file:{}", empty.display())))
        .expect_err("tệp rỗng");

    assert_eq!(data, vec![0xFF, 0xD8, 0x01, 0x02, 0xFF, 0xD9]);
    assert_eq!(missing.kind(), ErrorKind::Unavailable);
    assert_eq!(blank.kind(), ErrorKind::InvalidData);
    let _ = std::fs::remove_dir_all(&dir);
}
