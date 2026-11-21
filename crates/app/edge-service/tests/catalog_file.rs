//! Tệp catalog (thay server khi dev) điều khiển cả hệ thống: sửa tệp thì cấu hình trạm, người, thẻ và ảnh mặt đi qua đúng đường đồng bộ thật.

#![allow(
    clippy::expect_used,
    reason = "hàm trợ giúp của test; lỗi ở đây là hỏng môi trường test"
)]

#[path = "common/harness.rs"]
mod harness;

use std::sync::Arc;

use adapter_cloud_http::{
    Catalog, CredentialEntry, CredentialMethod, CredentialState, FileMasterData, PersonEntry,
    PersonKind, PersonStatus, PumpEntry, SensorEntry, TerminalEntry,
};
use adapter_sqlite::SqliteStore;
use edge_service::topology_task::ExecutionMode;
use edge_service::wiring::{EdgeService, Ports, ServiceSettings};
use harness::{FakeDevices, START_MS};
use station_core::{DurationMs, PumpId, TerminalId};
use station_ports::terminal_admin::TerminalCommand;
use station_testkit::clock::ManualClock;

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

fn person(
    id: i64,
    kind: PersonKind,
    code: &str,
    name: &str,
    credentials: Vec<CredentialEntry>,
) -> PersonEntry {
    PersonEntry {
        id,
        kind,
        code: code.to_string(),
        name: name.to_string(),
        plate: None,
        status: PersonStatus::Active,
        valid_from: None,
        valid_to: None,
        allowed_here: true,
        version: 1,
        credentials,
    }
}

fn catalog(image: &str) -> Catalog {
    let face = CredentialEntry {
        id: 30_001,
        method: CredentialMethod::Face,
        external_id: "DRV0001".to_string(),
        status: CredentialState::Active,
        image: Some(image.to_string()),
        version: 1,
    };
    Catalog {
        format: 1,
        revision: 1,
        pumps: vec![PumpEntry {
            id: 1,
            name: "Trụ 1".to_string(),
            note: None,
            enabled: true,
            version: 1,
            sensor: Some(SensorEntry {
                serial: 1234,
                com_port: "COM3".to_string(),
                baud: 9600,
                version: 1,
            }),
            terminal: Some(TerminalEntry {
                id: "T1".to_string(),
                host: "192.168.1.101".to_string(),
                port: 80,
                https: false,
                username: "admin".to_string(),
                password: "bi-mat".to_string(),
                version: 1,
            }),
        }],
        people: vec![
            person(
                1001,
                PersonKind::Driver,
                "DRV0001",
                "Tuấn",
                vec![card(20_001, "DCARD0001"), face],
            ),
            person(
                1,
                PersonKind::Vehicle,
                "VEH0001",
                "Xe 1",
                vec![card(10_001, "VCARD0001")],
            ),
        ],
    }
}

fn write(path: &std::path::Path, catalog: &Catalog) {
    std::fs::write(path, serde_json::to_string_pretty(catalog).expect("JSON")).expect("ghi tệp");
}

/// tệp catalog: dựng trụ theo cấu hình trong tệp, đẩy người, thẻ, ảnh mặt xuống máy, và quẹt được ngay; sửa tệp thì chu kỳ sau áp dụng
#[test]
fn the_catalog_file_drives_stations_people_and_terminals() {
    let dir = std::env::temp_dir().join(format!("edge-catalog-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tạo thư mục");
    let path = dir.join("catalog.json");
    write(&path, &catalog("C:\\anh\\tuan.jpg"));

    let store = Arc::new(SqliteStore::open_in_memory().expect("mở DB"));
    let clock = ManualClock::new(START_MS);
    let devices = Arc::new(FakeDevices::new());
    let ports = Ports {
        clock: Arc::new(clock.clone()),
        directory: store.clone(),
        audit: store.clone(),
        sales: store.clone(),
        outbox: store.clone(),
        repo: store.clone(),
        master: Arc::new(FileMasterData::new(&path)),
        cloud: Arc::new(adapter_cloud_http::MockCloudSink::new()),
    };
    let mut service = EdgeService::new(
        ports,
        devices.clone(),
        ExecutionMode::Inline,
        &ServiceSettings::default(),
    );

    // Vòng đầu: kéo từ tệp, dựng trụ 1 (cấu hình lấy từ tệp), đẩy xuống máy T1.
    service.step();
    assert_eq!(service.running_pumps(), vec![PumpId(1)]);
    let t1 = devices.admin.commands_for(&TerminalId::new("T1"));
    assert_eq!(
        t1.iter()
            .filter(|c| matches!(c, TerminalCommand::UpsertPerson { .. }))
            .count(),
        2
    );
    assert!(t1.iter().any(
        |c| matches!(c, TerminalCommand::UpsertFace { employee_no, .. } if employee_no == "DRV0001")
    ));

    // Quẹt mặt tài xế và thẻ xe: Directory (DB cục bộ) đã biết người từ tệp, nên mở khóa được.
    let terminal = devices.terminal("T1");
    let now = {
        use station_ports::clock::Clock;
        clock.now()
    };
    terminal.present(
        station_core::Credential {
            method: station_core::Method::Face,
            external_id: "DRV0001".to_string(),
        },
        now,
        1,
    );
    terminal.present(
        station_core::Credential {
            method: station_core::Method::Card,
            external_id: "VCARD0001".to_string(),
        },
        now,
        2,
    );
    service.step();
    assert!(
        devices
            .pump(1234)
            .control_commands()
            .contains(&station_ports::pump_driver::DriverCommand::AllowOn)
    );

    // Sửa tệp: thêm một tài xế mới (revision tăng). Chu kỳ đồng bộ sau thấy và đẩy xuống máy, không cần khởi động lại.
    let mut edited = catalog("C:\\anh\\tuan.jpg");
    edited.revision = 2;
    edited.people.push(person(
        1002,
        PersonKind::Driver,
        "DRV0002",
        "Bình",
        vec![card(20_002, "DCARD0002")],
    ));
    write(&path, &edited);
    devices.admin.clear();
    clock.advance(DurationMs::from_secs(61));
    service.step();

    let pushed = devices.admin.commands_for(&TerminalId::new("T1"));
    assert!(pushed.iter().any(|c| matches!(c, TerminalCommand::UpsertPerson { employee_no, .. } if employee_no == "DRV0002")));
    assert!(pushed.iter().any(
        |c| matches!(c, TerminalCommand::UpsertCard { card_no, .. } if card_no == "DCARD0002")
    ));
    let _ = std::fs::remove_dir_all(&dir);
}
