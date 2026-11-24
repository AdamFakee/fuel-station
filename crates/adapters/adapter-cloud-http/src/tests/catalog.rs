//! Test của `Catalog` (tệp danh mục JSON) và `FileMasterData` (nguồn danh mục đọc từ tệp).

use std::sync::atomic::{AtomicU64, Ordering};

use station_core::{ErrorKind, TimeMs};
use station_ports::master_data_source::{Change, Cursor, FaceSource, MasterDataSource};

use crate::{
    Catalog, CatalogError, CredentialEntry, CredentialMethod, CredentialState, FileMasterData,
    PersonEntry, PersonKind, PersonStatus, PumpEntry, SensorEntry, TerminalEntry, load_catalog,
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn pump(id: i64, com: &str, serial: u32, host: &str) -> PumpEntry {
    PumpEntry {
        id,
        name: format!("Trụ {id}"),
        note: None,
        enabled: true,
        version: 1,
        sensor: Some(SensorEntry {
            serial,
            com_port: com.to_string(),
            baud: 9600,
            version: 1,
        }),
        terminal: Some(TerminalEntry {
            id: format!("T{id}"),
            host: host.to_string(),
            port: 80,
            https: false,
            username: "admin".to_string(),
            password: "bi-mat".to_string(),
            version: 1,
        }),
    }
}

fn card(id: i64, number: &str) -> CredentialEntry {
    CredentialEntry {
        id,
        method: CredentialMethod::Card,
        external_id: number.to_string(),
        status: CredentialState::Active,
        image: None,
        version: 1,
    }
}

fn face(id: i64, code: &str, image: Option<&str>) -> CredentialEntry {
    CredentialEntry {
        id,
        method: CredentialMethod::Face,
        external_id: code.to_string(),
        status: CredentialState::Active,
        image: image.map(str::to_string),
        version: 1,
    }
}

fn driver() -> PersonEntry {
    PersonEntry {
        id: 1001,
        kind: PersonKind::Driver,
        code: "DRV0001".to_string(),
        name: "Tuấn".to_string(),
        plate: None,
        status: PersonStatus::Active,
        valid_from: Some(1_000),
        valid_to: Some(2_000),
        allowed_here: true,
        version: 1,
        credentials: vec![
            card(20_001, "DCARD0001"),
            face(30_001, "DRV0001", Some("C:\\anh\\tuan.jpg")),
        ],
    }
}

fn vehicle() -> PersonEntry {
    PersonEntry {
        id: 1,
        kind: PersonKind::Vehicle,
        code: "VEH0001".to_string(),
        name: "Xe tải 1".to_string(),
        plate: Some("51A-123.45".to_string()),
        status: PersonStatus::Active,
        valid_from: None,
        valid_to: None,
        allowed_here: true,
        version: 1,
        credentials: vec![card(10_001, "VCARD0001")],
    }
}

fn sample() -> Catalog {
    Catalog {
        format: 1,
        revision: 5,
        pumps: vec![
            pump(1, "COM3", 1234, "192.168.1.101"),
            pump(2, "COM4", 1235, "192.168.1.102"),
        ],
        people: vec![driver(), vehicle()],
    }
}

fn temp_file(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "catalog-test-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).expect("tạo thư mục");
    dir.join(name)
}

fn write(path: &std::path::Path, catalog: &Catalog) {
    std::fs::write(path, serde_json::to_string_pretty(catalog).expect("JSON")).expect("ghi tệp");
}

fn invalid(catalog: &Catalog) -> String {
    match catalog.validate().expect_err("đáng lẽ sai") {
        CatalogError::Invalid(message) => message,
        CatalogError::UnsupportedFormat { found } => format!("format {found}"),
    }
}

// ---- định dạng JSON ----------------------------------------------------------------------------------

/// ghi ra JSON rồi đọc lại cho đúng bản gốc; tên trường và giá trị enum dễ đọc, dễ sửa tay
#[test]
fn catalog_round_trips_through_readable_json() {
    let catalog = sample();

    let json = serde_json::to_string_pretty(&catalog).expect("JSON");
    let back: Catalog = serde_json::from_str(&json).expect("đọc lại");

    assert_eq!(back, catalog);
    assert!(
        json.contains("\"kind\": \"driver\"")
            && json.contains("\"method\": \"face\"")
            && json.contains("\"status\": \"active\"")
    );
}

/// tệp tối giản (thiếu các trường tùy chọn) vẫn đọc được
#[test]
fn optional_fields_may_be_omitted_in_hand_written_json() {
    let json = r#"{
        "format": 1, "revision": 1,
        "pumps": [{"id": 1, "name": "Trụ 1", "enabled": true, "version": 1}],
        "people": [{"id": 7, "kind": "driver", "code": "A1", "name": "An", "status": "active", "version": 1}]
    }"#;

    let catalog: Catalog = serde_json::from_str(json).expect("đọc được");

    assert!(catalog.pumps[0].sensor.is_none() && catalog.pumps[0].terminal.is_none());
    assert!(catalog.people[0].credentials.is_empty() && catalog.people[0].valid_from.is_none());
    assert!(catalog.validate().is_ok());
}

/// mật khẩu máy chấm công không lọt ra `Debug`
#[test]
fn the_terminal_password_is_hidden_in_debug_output() {
    let text = format!("{:?}", sample());

    assert!(!text.contains("bi-mat"), "mật khẩu lọt ra: {text}");
}

// ---- đổi sang Change -------------------------------------------------------------------------------------

/// thứ tự: cấu hình trạm, người, credential, ảnh mặt (người luôn đứng trước credential của họ)
#[test]
fn changes_come_in_the_order_the_local_database_needs() {
    let changes = sample().to_changes().expect("hợp lệ");

    let order: Vec<&str> = changes
        .iter()
        .map(|c| match c {
            Change::Pump(_) => "pump",
            Change::Sensor(_) => "sensor",
            Change::Terminal(_) => "terminal",
            Change::Party(_) => "party",
            Change::Credential(_) => "credential",
            Change::Face(_) => "face",
            Change::Removed(_) => "removed",
            Change::Gone { .. } => "gone",
        })
        .collect();
    assert_eq!(
        order,
        vec![
            "pump",
            "sensor",
            "terminal",
            "pump",
            "sensor",
            "terminal", // 2 trụ
            "party",
            "party", // người
            "credential",
            "credential",
            "credential", // thẻ tài xế, mặt, thẻ xe
            "face",       // ảnh mặt
        ]
    );
}

/// các trường được chuyển đúng: giây thành mili giây, ảnh thành `file:`, mật khẩu thành `Secret`, biển số
#[test]
fn fields_are_converted_faithfully() {
    let changes = sample().to_changes().expect("hợp lệ");

    let party = changes
        .iter()
        .find_map(|c| match c {
            Change::Party(p) if p.person.code == "DRV0001" => Some(p),
            _ => None,
        })
        .expect("có tài xế");
    assert_eq!(
        (party.person.valid_from, party.person.valid_to),
        (Some(TimeMs(1_000_000)), Some(TimeMs(2_000_000)))
    );
    assert_eq!(party.version, 1);
    let vehicle_party = changes
        .iter()
        .find_map(|c| match c {
            Change::Party(p) if p.person.code == "VEH0001" => Some(p),
            _ => None,
        })
        .expect("có xe");
    assert_eq!(vehicle_party.plate.as_deref(), Some("51A-123.45"));
    let terminal = changes
        .iter()
        .find_map(|c| match c {
            Change::Terminal(t) if t.id.as_str() == "T2" => Some(t),
            _ => None,
        })
        .expect("có máy T2");
    assert_eq!(
        (
            terminal.host.as_str(),
            terminal.port,
            terminal.password.expose()
        ),
        ("192.168.1.102", 80, "bi-mat")
    );
    let image = changes
        .iter()
        .find_map(|c| match c {
            Change::Face(f) => Some(f),
            _ => None,
        })
        .expect("có ảnh");
    assert_eq!(
        image.source,
        FaceSource::Url("file:C:\\anh\\tuan.jpg".to_string())
    );
}

/// credential mặt chưa có ảnh thì chưa sinh bản ghi ảnh (máy chưa đẩy được mặt)
#[test]
fn a_face_without_an_image_produces_no_face_record() {
    let mut catalog = sample();
    catalog.people[0].credentials[1].image = None;

    let changes = catalog.to_changes().expect("hợp lệ");

    assert!(!changes.iter().any(|c| matches!(c, Change::Face(_))));
}

// ---- kiểm tra nội dung -----------------------------------------------------------------------------------

/// mỗi luật nghiệp vụ và ràng buộc của DB được bắt sớm, kèm thông báo chỉ rõ chỗ sai
#[test]
fn validation_reports_each_kind_of_mistake_with_a_clear_message() {
    let mut duplicate_code = sample();
    duplicate_code.people[1].code = "DRV0001".to_string();
    assert!(invalid(&duplicate_code).contains("mã DRV0001 bị trùng"));

    let mut bad_code = sample();
    bad_code.people[0].code = "DRV 01".to_string();
    assert!(invalid(&bad_code).contains("chỉ chữ và số"));

    let mut vehicle_with_face = sample();
    vehicle_with_face.people[1]
        .credentials
        .push(face(10_009, "VEH0001", None));
    assert!(invalid(&vehicle_with_face).contains("xe chỉ có thẻ"));

    let mut driver_with_plate = sample();
    driver_with_plate.people[0].plate = Some("51A".to_string());
    assert!(invalid(&driver_with_plate).contains("tài xế không có biển số"));

    let mut zero_version = sample();
    zero_version.people[0].version = 0;
    assert!(invalid(&zero_version).contains("version phải từ 1"));

    let mut reversed_validity = sample();
    reversed_validity.people[0].valid_from = Some(5_000);
    reversed_validity.people[0].valid_to = Some(1_000);
    assert!(invalid(&reversed_validity).contains("valid_from phải trước valid_to"));

    let mut same_number = sample();
    same_number.people[1]
        .credentials
        .push(card(10_002, "DCARD0001"));
    assert!(invalid(&same_number).contains("hai credential còn hiệu lực"));

    let mut image_on_card = sample();
    image_on_card.people[0].credentials[0].image = Some("x.jpg".to_string());
    assert!(invalid(&image_on_card).contains("chỉ credential khuôn mặt mới có ảnh"));
}

/// một số thẻ đã thu hồi thì dùng lại được cho credential khác (khớp ràng buộc DB: chỉ cấm trùng khi cả hai còn hiệu lực)
#[test]
fn a_revoked_number_can_be_reused_by_an_active_credential() {
    let mut catalog = sample();
    catalog.people[0].credentials[0].status = CredentialState::Revoked;
    catalog.people[1]
        .credentials
        .push(card(10_002, "DCARD0001"));

    assert!(catalog.validate().is_ok());
}

/// cấu hình trạm sai: trùng COM, trùng serial, trùng địa chỉ, trùng máy, cổng sai
#[test]
fn station_configuration_mistakes_are_caught() {
    let mut same_com = sample();
    same_com.pumps[1].sensor.as_mut().expect("có").com_port = "com3".to_string();
    assert!(invalid(&same_com).contains("cổng COM3 dùng cho hai trụ"));

    // Cùng serial nhưng khác cổng COM là hợp lệ: cảm biến nhận diện theo (cổng COM, serial).
    let mut same_serial = sample();
    same_serial.pumps[1].sensor.as_mut().expect("có").serial = 1234;
    same_serial
        .validate()
        .expect("serial được phép trùng khi khác cổng COM");

    let mut same_address = sample();
    same_address.pumps[1].terminal.as_mut().expect("có").host = "192.168.1.101".to_string();
    assert!(invalid(&same_address).contains("cùng địa chỉ"));

    let mut bad_port = sample();
    bad_port.pumps[0].terminal.as_mut().expect("có").port = 70_000;
    assert!(invalid(&bad_port).contains("cổng 70000 không hợp lệ"));
}

/// định dạng lạ thì từ chối thay vì đoán
#[test]
fn an_unknown_format_is_rejected() {
    let mut catalog = sample();
    catalog.format = 99;

    assert_eq!(
        catalog.validate(),
        Err(CatalogError::UnsupportedFormat { found: 99 })
    );
}

// ---- nguồn danh mục đọc từ tệp ---------------------------------------------------------------------------

/// chưa có cursor thì nhận toàn bộ; cursor đúng revision hiện tại thì rỗng; revision đổi thì nhận lại toàn bộ
#[test]
fn file_source_uses_the_revision_as_its_cursor() {
    let path = temp_file("catalog.json");
    write(&path, &sample());
    let source = FileMasterData::new(&path);

    let first = source.pull(None).expect("không lỗi");
    let unchanged = source.pull(Some(&first.next_cursor)).expect("không lỗi");
    let mut edited = sample();
    edited.revision = 6;
    edited.people[0].name = "Tuấn mới".to_string();
    edited.people[0].version = 2;
    write(&path, &edited);
    let after_edit = source.pull(Some(&first.next_cursor)).expect("không lỗi");

    assert_eq!(first.next_cursor, Cursor("5".to_string()));
    assert_eq!(first.changes.len(), 12);
    assert!(!first.has_more);
    assert!(unchanged.changes.is_empty() && unchanged.next_cursor == first.next_cursor);
    assert_eq!(after_edit.next_cursor, Cursor("6".to_string()));
    assert_eq!(
        after_edit.changes.len(),
        12,
        "gửi lại toàn bộ; bên nhận chỉ áp bản mới hơn"
    );
}

/// chưa có tệp là như chưa có mạng (thử lại được); tệp hỏng hoặc nội dung sai là `InvalidData`, không áp nửa vời
#[test]
fn missing_corrupt_and_invalid_files_are_classified() {
    let missing = FileMasterData::new(temp_file("khong-co.json"))
        .pull(None)
        .expect_err("không có tệp");
    assert!(missing.is_retryable());

    let corrupt_path = temp_file("hong.json");
    std::fs::write(&corrupt_path, "{ khong phai json").expect("ghi");
    let corrupt = FileMasterData::new(&corrupt_path)
        .pull(None)
        .expect_err("JSON hỏng");
    assert_eq!(corrupt.kind(), ErrorKind::InvalidData);

    let wrong_path = temp_file("sai.json");
    let mut wrong = sample();
    wrong.people[1].code = "DRV0001".to_string();
    write(&wrong_path, &wrong);
    let invalid_content = FileMasterData::new(&wrong_path)
        .pull(None)
        .expect_err("nội dung sai");
    assert_eq!(invalid_content.kind(), ErrorKind::InvalidData);
    assert!(invalid_content.message().contains("bị trùng"));
}

/// `load_catalog` đọc được tệp hợp lệ
#[test]
fn load_catalog_reads_a_valid_file() {
    let path = temp_file("catalog.json");
    write(&path, &sample());

    let loaded = load_catalog(&path).expect("hợp lệ");

    assert_eq!(loaded, sample());
}
