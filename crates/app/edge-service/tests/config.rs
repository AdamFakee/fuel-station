//! Cấu hình cục bộ tối thiểu.

use edge_service::config::{ConfigError, EdgeConfig, default_conf_path, resolve_conf_path};
use std::path::PathBuf;

const MINIMAL: &str = "
# edge.conf
server_url = https://cloud.example.com
token      = bi-mat
data_dir   = C:\\fuel-station\\data
";

/// đủ ba khóa bắt buộc, còn lại dùng mặc định
#[test]
fn parses_the_minimal_config_with_defaults() {
    let config = EdgeConfig::parse(MINIMAL).expect("hợp lệ");

    assert_eq!(config.server_url, "https://cloud.example.com");
    assert_eq!(config.token.expose(), "bi-mat");
    assert_eq!(config.data_dir.to_string_lossy(), "C:\\fuel-station\\data");
    assert_eq!(
        (
            config.max_limit_ml,
            config.step_interval_ms,
            config.utc_offset_minutes
        ),
        (500_000, 500, 420)
    );
}

/// khóa tùy chọn và chú thích cuối dòng
#[test]
fn optional_keys_and_trailing_comments_work() {
    let text = format!(
        "{MINIMAL}\nmax_limit_ml = 200000 # 200 lít\nstep_interval_ms = 250\nutc_offset_min = 0\n"
    );

    let config = EdgeConfig::parse(&text).expect("hợp lệ");

    assert_eq!(
        (
            config.max_limit_ml,
            config.step_interval_ms,
            config.utc_offset_minutes
        ),
        (200_000, 250, 0)
    );
    assert_eq!(config.service_settings().controller.limit.0, 200_000);
}

/// không có trụ, cổng COM hay máy chấm công trong cấu hình cục bộ: thêm vào là lỗi (khóa lạ), vì chúng chỉ do server cấp
#[test]
fn station_hardware_cannot_be_configured_locally() {
    let text = format!("{MINIMAL}\ncom_port = COM3\n");

    let error = EdgeConfig::parse(&text).expect_err("khóa lạ");

    assert!(matches!(error, ConfigError::UnknownKey { ref key, .. } if key == "com_port"));
}

/// thiếu khóa bắt buộc, dòng sai, số sai
#[test]
fn reports_missing_keys_bad_lines_and_bad_numbers() {
    assert_eq!(
        EdgeConfig::parse("server_url = x\ntoken = z")
            .expect_err("thiếu")
            .to_string(),
        "thiếu khóa bắt buộc \"data_dir\""
    );
    assert!(matches!(
        EdgeConfig::parse("khong co dau bang").expect_err("sai dòng"),
        ConfigError::BadLine { line: 1, .. }
    ));
    let bad_number = format!("{MINIMAL}\nmax_limit_ml = nhieu\n");
    assert!(matches!(
        EdgeConfig::parse(&bad_number).expect_err("số sai"),
        ConfigError::BadNumber { .. }
    ));
}

/// token không lọt ra Debug
#[test]
fn the_token_never_appears_in_debug_output() {
    let config = EdgeConfig::parse(MINIMAL).expect("hợp lệ");

    let text = format!("{config:?}");

    assert!(!text.contains("bi-mat"), "token lọt ra: {text}");
}

/// tệp không tồn tại là lỗi rõ ràng
#[test]
fn a_missing_file_is_reported() {
    let error =
        EdgeConfig::load(std::path::Path::new("khong-ton-tai.conf")).expect_err("không có tệp");

    assert!(matches!(error, ConfigError::Unreadable { .. }));
}

/// `catalog_file` là tùy chọn: có thì đọc, không thì `None` (dùng dữ liệu giả)
#[test]
fn the_catalog_file_is_optional() {
    let without = EdgeConfig::parse(MINIMAL).expect("hợp lệ");
    let with = EdgeConfig::parse(&format!(
        "{MINIMAL}\ncatalog_file = D:\\dev\\catalog.json\n"
    ))
    .expect("hợp lệ");

    assert!(without.catalog_file.is_none());
    assert_eq!(
        with.catalog_file.expect("có").to_string_lossy(),
        "D:\\dev\\catalog.json"
    );
}

/// tham số dòng lệnh thắng biến môi trường, biến môi trường thắng tệp ở thư mục hiện tại, tệp mặc định là cuối cùng
#[test]
fn conf_path_priority_is_arg_then_env_then_local_then_machine_default() {
    let arg = Some("x.conf".to_string());
    let env = Some("y.conf".to_string());
    assert_eq!(
        resolve_conf_path(arg, env.clone(), true, None),
        PathBuf::from("x.conf")
    );
    assert_eq!(
        resolve_conf_path(None, env, true, None),
        PathBuf::from("y.conf")
    );
    assert_eq!(
        resolve_conf_path(None, None, true, None),
        PathBuf::from("edge.conf")
    );
    assert_eq!(
        resolve_conf_path(None, None, false, None),
        default_conf_path(None)
    );
    // chuỗi rỗng coi như không có
    assert_eq!(
        resolve_conf_path(Some(String::new()), Some(String::new()), false, None),
        default_conf_path(None)
    );
}

/// đường dẫn mặc định theo hệ điều hành
#[test]
fn default_conf_path_is_fixed_per_platform() {
    if cfg!(windows) {
        assert_eq!(
            default_conf_path(Some(r"D:\Data")),
            PathBuf::from(r"D:\Data\FuelStation\edge.conf")
        );
        assert_eq!(
            default_conf_path(None),
            PathBuf::from(r"C:\ProgramData\FuelStation\edge.conf")
        );
    } else {
        assert_eq!(
            default_conf_path(None),
            PathBuf::from("/etc/fuel-station/edge.conf")
        );
    }
}

/// tệp đã cài từ bản cũ vẫn có dòng `station_id`: chấp nhận và bỏ qua, không báo khóa lạ
#[test]
fn still_accepts_the_retired_station_id_key() {
    let text = format!(
        "{MINIMAL}
station_id = TRAM-01
"
    );

    let config = EdgeConfig::parse(&text).expect("khóa cũ vẫn hợp lệ");

    assert_eq!(config.server_url, "https://cloud.example.com");
}
