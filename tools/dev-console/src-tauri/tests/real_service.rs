//! Thử NGUYÊN VÒNG với edge-service THẬT và backend thật chạy trên máy này (không mock). Chạy tay:
//!
//! ```text
//! cd tools\dev-console\src-tauri
//! cargo test --test real_service -- --ignored --nocapture
//! ```
//!
//! Cần: backend Go chạy ở `http://localhost:8080` đã nạp dữ liệu, và `dev/edge-local.conf` (khóa API của trạm Cầu Giấy).

use std::time::{Duration, Instant};

use dev_console::{ops, service};

fn conf() -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    root.join("dev").join("edge-local.conf").canonicalize().unwrap().to_string_lossy().trim_start_matches(r"\?\").to_string()
}

fn wait_for(what: &str, secs: u64, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        if done() {
            return;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    panic!("quá hạn chờ: {what}");
}

#[test]
#[ignore = "cần backend thật ở localhost:8080 và dev/edge-local.conf"]
fn controls_the_real_edge_service_against_the_real_backend() {
    let conf = conf();
    let db = {
        let dir = ops::read_edge_conf(&conf).unwrap().iter().find(|r| r["key"] == "data_dir").unwrap()["value"].as_str().unwrap().to_string();
        std::path::Path::new(&dir).join("edge.db").to_string_lossy().into_owned()
    };

    // 0. Chưa chạy
    assert_eq!(service::status(&conf)["running"], false, "đang có edge-service chạy sẵn, hãy dừng trước");

    // 1. Kết nối server: tới được và khóa API hợp lệ
    let check = service::cloud_check(&conf, None).unwrap();
    assert_eq!(check["reachable"], true, "{check}");
    assert_eq!(check["authenticated"], true, "{check}");

    // 1b. Cấu hình đầy đủ của trạm trên server, mật khẩu máy chấm công mặc định bị che
    let config = service::server_config(&conf, false).unwrap();
    assert!(config["pumps"].as_array().unwrap().len() >= 2, "{config}");
    assert!(config["counts"]["drivers"].as_i64().unwrap() > 0);
    let first_terminal = &config["pumps"][0]["terminal"];
    assert_eq!(first_terminal["password"], "••••••••", "mật khẩu phải bị che");
    let shown = service::server_config(&conf, true).unwrap();
    assert_ne!(shown["pumps"][0]["terminal"]["password"], "••••••••");

    // 2. Bật dịch vụ thật
    let started = service::start(&conf).unwrap();
    println!("đã bật: {started}");
    wait_for("dịch vụ chạy", 10, || service::status(&conf)["running"] == true);

    // 3. Dịch vụ kéo danh mục từ backend thật vào DB của nó
    wait_for("kéo danh mục từ backend", 30, || ops::sync_cursor(&db).ok().flatten().is_some());
    let overview = ops::outbox_overview(&db).unwrap();
    println!("outbox: {overview}");
    let counts = ops::db_overview(&db).unwrap();
    let party = counts["counts"].as_array().unwrap().iter().find(|r| r["bảng"] == "người và xe").unwrap()["số"].as_i64().unwrap();
    assert!(party > 0, "chưa có người và xe từ backend");

    // 3b. Biết từng trụ đang lấy từ đâu: bộ số, máy chấm công, và tình trạng chạy suy từ nhật ký
    wait_for("tình trạng chạy của trụ", 40, || service::pump_runtime(&conf).contains_key(&1));
    let runtime = service::pump_runtime(&conf);
    let pumps = ops::pumps_overview(&db).unwrap();
    assert!(pumps.len() >= 2, "cần các trụ của trạm");
    for pump in &pumps {
        let id = pump["id"].as_i64().unwrap();
        let state = runtime.get(&id).map_or("chưa rõ", |(state, _)| state.as_str());
        println!("trụ {id} {} · {} · máy {} · {state}", pump["name"], pump["com_port"], pump["terminal_host"]);
        assert!(pump["com_port"].is_string() && pump["terminal_host"].is_string(), "trụ thiếu bộ số hoặc máy chấm công");
    }

    // 4. Đã kéo hết: không còn thay đổi chưa kéo
    let after = service::cloud_check(&conf, Some(&db)).unwrap();
    assert_eq!(after["pending_changes"], 0, "{after}");

    // 5. Nhật ký có dòng thật của dịch vụ
    let log = service::log_tail(&conf, 50).unwrap().join("\n");
    assert!(log.contains("danh mục lấy từ server"), "{log}");

    // 6. Dừng êm
    let stopped = service::stop(&conf).unwrap();
    println!("đã dừng: {stopped}");
    assert_eq!(stopped["how"], "êm");
    assert_eq!(service::status(&conf)["running"], false);
}
