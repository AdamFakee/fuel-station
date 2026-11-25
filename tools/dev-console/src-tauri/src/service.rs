//! Điều khiển `edge-service` THẬT từ dev-console: bật, dừng êm, xem nhật ký, kiểm tra kết nối server và quản lý outbox.
//! Không có dữ liệu giả ở đây: mọi thứ đọc từ tiến trình, tệp nhật ký, DB của dịch vụ và chính server.
//!
//! Dừng êm: tạo tệp `stop.flag` trong thư mục dữ liệu, `edge-service` thấy thì dừng như Ctrl+C (khóa van các trụ trước khi thoát).
//! Chỉ khi quá hạn mới ép tắt. Tệp `edge.pid` do dịch vụ tự ghi, nên nhận ra được cả dịch vụ không do công cụ này bật.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::diagnosis::{self, Probe};
use crate::ops;

/// Tạo lệnh chạy ngầm: trên Windows ứng dụng giao diện (Tauri) mà gọi chương trình dòng lệnh (`sc`, `tasklist`, `taskkill`, `cargo`)
/// thì hệ điều hành mở một cửa sổ terminal nhấp nháy. `CREATE_NO_WINDOW` chặn việc đó. Mọi lệnh phụ trong tệp này phải đi qua đây.
fn hidden_command(program: &str) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command
}

/// Tiến trình do công cụ này bật (nếu có).
struct Spawned {
    child: Child,
    started: Instant,
}

static SPAWNED: Mutex<Option<Spawned>> = Mutex::new(None);

/// Thời gian chờ dịch vụ dừng êm trước khi ép tắt.
const STOP_GRACE: Duration = Duration::from_secs(40);

/// Đọc một khóa của `edge.conf`.
fn conf_value(conf_path: &str, key: &str) -> Option<String> {
    ops::read_edge_conf(conf_path)
        .ok()?
        .iter()
        .find(|row| row["key"] == key)
        .and_then(|row| row["value"].as_str().map(str::to_string))
        .filter(|value| !value.is_empty())
}

fn data_dir(conf_path: &str) -> Result<PathBuf, String> {
    conf_value(conf_path, "data_dir")
        .map(PathBuf::from)
        .ok_or_else(|| "edge.conf chưa có data_dir".to_string())
}

/// Gốc dự án: thư mục tổ tiên có `Cargo.toml` và `crates/`.
fn project_root() -> Option<PathBuf> {
    let mut starts = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        starts.push(exe);
    }
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }
    starts
        .iter()
        .flat_map(|start| start.ancestors().map(Path::to_path_buf).collect::<Vec<_>>())
        .find(|dir| dir.join("Cargo.toml").exists() && dir.join("crates").join("app").join("edge-service").exists())
}

/// Tên tệp chạy: `edge-service.exe` trên Windows, `edge-service` trên Linux.
fn exe_name() -> String {
    format!("edge-service{}", std::env::consts::EXE_SUFFIX)
}

/// Tên dịch vụ đã đăng ký với hệ điều hành bởi script trong `deploy/` (Windows Service hoặc unit systemd).
const SERVICE_NAME_WINDOWS: &str = "FuelStationEdge";
const SERVICE_NAME_LINUX: &str = "fuel-station-edge";

/// Nơi cài đặt chuẩn của `edge-service` (khớp `deploy/`): Windows `%ProgramFiles%\FuelStation`, Linux `/opt/fuel-station`.
fn install_dir() -> PathBuf {
    if cfg!(windows) {
        let base = std::env::var("ProgramFiles").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| r"C:\Program Files".to_string());
        Path::new(&base).join("FuelStation")
    } else {
        PathBuf::from("/opt/fuel-station")
    }
}

/// Tệp chạy của `edge-service`: bản đã cài (cạnh dev-console hoặc ở thư mục cài đặt chuẩn), không có thì bản mới nhất
/// trong `target/release` hoặc `target/debug` của dự án (máy dev).
fn find_exe() -> Option<PathBuf> {
    let name = exe_name();
    let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join(&name)));
    if let Some(path) = beside.into_iter().chain([install_dir().join(&name)]).find(|path| path.exists()) {
        return Some(path);
    }
    let root = project_root()?;
    ["release", "debug"]
        .iter()
        .map(|profile| root.join("target").join(profile).join(&name))
        .filter(|path| path.exists())
        .max_by_key(|path| std::fs::metadata(path).and_then(|m| m.modified()).ok())
}

/// Dịch vụ đã đăng ký với hệ điều hành chưa (bằng script trong `deploy/`). Có thì bật và dừng thông qua nó.
fn managed_service_exists() -> bool {
    if cfg!(windows) {
        hidden_command("sc").args(["query", SERVICE_NAME_WINDOWS]).output().map(|o| o.status.success()).unwrap_or(false)
    } else {
        hidden_command("systemctl").args(["cat", &format!("{SERVICE_NAME_LINUX}.service")]).output().map(|o| o.status.success()).unwrap_or(false)
    }
}

/// Bật dịch vụ đã đăng ký với hệ điều hành. Cần quyền: người dùng phải thuộc nhóm được phép (xem `deploy/README.md`).
fn start_managed() -> Result<(), String> {
    let output = if cfg!(windows) {
        hidden_command("sc").args(["start", SERVICE_NAME_WINDOWS]).output()
    } else {
        hidden_command("systemctl").args(["start", SERVICE_NAME_LINUX]).output()
    }
    .map_err(|e| format!("không chạy được lệnh bật dịch vụ: {e}"))?;
    if output.status.success() {
        return Ok(());
    }
    let detail = String::from_utf8_lossy(&output.stdout).to_string() + &String::from_utf8_lossy(&output.stderr);
    Err(format!("không bật được dịch vụ của hệ điều hành (thiếu quyền?): {}", detail.trim()))
}

fn pid_alive(pid: u32) -> bool {
    if cfg!(windows) {
        hidden_command("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output()
            .map(|out| String::from_utf8_lossy(&out.stdout).contains(&pid.to_string()))
            .unwrap_or(false)
    } else {
        // `kill -0` không gửi tín hiệu, chỉ hỏi tiến trình còn đó không
        hidden_command("kill").args(["-0", &pid.to_string()]).output().map(|out| out.status.success()).unwrap_or(false)
    }
}

/// Ép tắt tiến trình (khi dừng êm quá hạn).
fn kill_pid(pid: u32) {
    if cfg!(windows) {
        let _ = hidden_command("taskkill").args(["/PID", &pid.to_string(), "/F"]).output();
    } else {
        let _ = hidden_command("kill").args(["-9", &pid.to_string()]).output();
    }
}

/// PID của dịch vụ đang chạy: tiến trình do ta bật, hoặc tệp `edge.pid` mà tiến trình còn sống.
fn running_pid(conf_path: &str) -> Option<(u32, &'static str)> {
    if let Ok(mut guard) = SPAWNED.lock()
        && let Some(spawned) = guard.as_mut()
    {
        match spawned.child.try_wait() {
            Ok(None) => return Some((spawned.child.id(), "dev-console")),
            _ => *guard = None,
        }
    }
    let dir = data_dir(conf_path).ok()?;
    let pid: u32 = std::fs::read_to_string(dir.join("edge.pid")).ok()?.trim().parse().ok()?;
    pid_alive(pid).then_some((pid, "bên ngoài"))
}

/// Trạng thái dịch vụ: đang chạy hay không, ai bật, đã chạy bao lâu, tệp chạy tìm được, chế độ nói chuyện server.
pub fn status(conf_path: &str) -> Value {
    let running = running_pid(conf_path);
    let uptime = SPAWNED
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|spawned| spawned.started.elapsed().as_secs()));
    json!({
        "running": running.is_some(),
        "pid": running.map(|(pid, _)| pid),
        "started_by": running.map(|(_, who)| who),
        "uptime_s": if running.is_some_and(|(_, who)| who == "dev-console") { uptime } else { None },
        "exe": find_exe().map(|p| p.to_string_lossy().into_owned()),
        "server_url": conf_value(conf_path, "server_url"),
        "cloud": conf_value(conf_path, "cloud").unwrap_or_else(|| "mock".to_string()),
        "catalog_file": conf_value(conf_path, "catalog_file"),
    })
}

/// Biên dịch `edge-service` (khi chưa có tệp chạy). Trả nhật ký biên dịch rút gọn.
fn build() -> Result<(), String> {
    let root = project_root().ok_or("không tìm thấy gốc dự án để biên dịch edge-service")?;
    let output = hidden_command("cargo")
        .args(["build", "-p", "edge-service"])
        .current_dir(&root)
        .output()
        .map_err(|e| format!("không chạy được cargo: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let tail: String = String::from_utf8_lossy(&output.stderr).lines().rev().take(8).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
        Err(format!("biên dịch edge-service lỗi:\n{tail}"))
    }
}

/// Bật `edge-service` với `edge.conf` này. Nhật ký ghi vào `<data_dir>/service.log`.
pub fn start(conf_path: &str) -> Result<Value, String> {
    if running_pid(conf_path).is_some() {
        return Err("edge-service đang chạy rồi".to_string());
    }
    let dir = data_dir(conf_path)?;
    // Đã cài thành dịch vụ của hệ điều hành thì bật qua nó (để nhật ký, quyền và cơ chế tự chạy lại đúng như thật)
    if managed_service_exists() {
        start_managed()?;
        let deadline = Instant::now() + Duration::from_secs(15);
        while Instant::now() < deadline {
            if let Some((pid, _)) = running_pid(conf_path) {
                return Ok(json!({ "pid": pid, "exe": "dịch vụ của hệ điều hành", "managed": true }));
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        return Err("đã gửi lệnh bật dịch vụ nhưng 15 giây sau vẫn chưa thấy chạy, hãy xem nhật ký".to_string());
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("không tạo được thư mục dữ liệu: {e}"))?;
    let exe = match find_exe() {
        Some(exe) => exe,
        None => {
            build()?;
            find_exe().ok_or_else(|| format!("biên dịch xong nhưng không thấy {}", exe_name()))?
        }
    };
    let log = std::fs::File::create(dir.join("service.log")).map_err(|e| format!("không mở được service.log: {e}"))?;
    let log_err = log.try_clone().map_err(|e| e.to_string())?;
    let mut command = Command::new(&exe);
    command.arg(conf_path).env("EDGE_LOG", "info").stdout(Stdio::from(log)).stderr(Stdio::from(log_err)).stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let child = command.spawn().map_err(|e| format!("không bật được {}: {e}", exe.display()))?;
    let pid = child.id();
    *SPAWNED.lock().map_err(|e| e.to_string())? = Some(Spawned { child, started: Instant::now() });
    Ok(json!({ "pid": pid, "exe": exe.to_string_lossy() }))
}

/// Dừng êm; quá hạn thì ép tắt. Trả cách đã dừng.
pub fn stop(conf_path: &str) -> Result<Value, String> {
    let Some((pid, _)) = running_pid(conf_path) else {
        return Err("edge-service không chạy".to_string());
    };
    let dir = data_dir(conf_path)?;
    std::fs::write(dir.join("stop.flag"), b"stop").map_err(|e| format!("không ghi được stop.flag: {e}"))?;
    let deadline = Instant::now() + STOP_GRACE;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(300));
        if running_pid(conf_path).is_none() {
            return Ok(json!({ "pid": pid, "how": "êm" }));
        }
    }
    kill_pid(pid);
    let _ = std::fs::remove_file(dir.join("stop.flag"));
    if let Ok(mut guard) = SPAWNED.lock() {
        *guard = None;
    }
    Ok(json!({ "pid": pid, "how": "ép tắt (quá hạn chờ dừng êm)" }))
}

/// Yêu cầu dịch vụ đồng bộ ngay (không chờ nhịp 60 giây): tạo `sync.flag`, dịch vụ nhận ở vòng kế tiếp.
pub fn sync_now(conf_path: &str) -> Result<(), String> {
    if running_pid(conf_path).is_none() {
        return Err("dịch vụ đang tắt, hãy bật dịch vụ trước".to_string());
    }
    let dir = data_dir(conf_path)?;
    std::fs::write(dir.join("sync.flag"), b"sync").map_err(|e| format!("không ghi được sync.flag: {e}"))
}

/// `lines` dòng cuối của nhật ký dịch vụ.
pub fn log_tail(conf_path: &str, lines: usize) -> Result<Vec<String>, String> {
    let path = data_dir(conf_path)?.join("service.log");
    let text = std::fs::read_to_string(&path).map_err(|_| "chưa có nhật ký (dịch vụ chưa được bật từ công cụ này)".to_string())?;
    let all: Vec<&str> = text.lines().collect();
    let skip = all.len().saturating_sub(lines);
    Ok(all[skip..].iter().map(|line| (*line).to_string()).collect())
}

/// Số trụ đứng ngay sau `prefix` trong dòng nhật ký, ví dụ `topology: đã chạy trụ 3 (...)` thành 3.
fn pump_after(line: &str, prefix: &str) -> Option<i64> {
    let rest = line.split(prefix).nth(1)?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// Tình trạng chạy của từng trụ, suy ra từ nhật ký dịch vụ: `(số trụ) -> (trạng thái, ghi chú)`.
/// Trạng thái: `chạy` (đã mở cổng và đang hỏi bộ số), `lỗi` (chưa chạy được), `dừng`. Ghi chú là cảnh báo gần nhất của trụ đó.
pub fn pump_runtime(conf_path: &str) -> std::collections::HashMap<i64, (String, String)> {
    let mut map: std::collections::HashMap<i64, (String, String)> = std::collections::HashMap::new();
    let Ok(lines) = log_tail(conf_path, 2000) else { return map };
    for line in &lines {
        if let Some(pump) = pump_after(line, "topology: đã chạy trụ ") {
            map.insert(pump, ("chạy".to_string(), String::new()));
        } else if let Some(pump) = pump_after(line, "topology: chưa chạy được trụ ") {
            let reason = line.split_once(&format!("trụ {pump}: ")).map_or("", |(_, rest)| rest);
            map.insert(pump, ("lỗi".to_string(), reason.to_string()));
        } else if let Some(pump) = pump_after(line, "topology: đã dừng trụ ") {
            map.insert(pump, ("dừng".to_string(), String::new()));
        } else if line.starts_with("[WARN ] trụ ") || line.starts_with("[ERROR] trụ ") {
            if let Some(pump) = pump_after(line, "] trụ ") {
                let note = line.split_once(&format!("trụ {pump}: ")).map_or("", |(_, rest)| rest).to_string();
                let state = map.get(&pump).map_or_else(|| "chạy".to_string(), |(state, _)| state.clone());
                map.insert(pump, (state, note));
            }
        }
    }
    map
}

/// Cấu hình ĐẦY ĐỦ của trạm hiện tại đang có trên server, kéo trực tiếp (không qua DB của dịch vụ): trụ kèm bộ số và máy chấm công,
/// người và xe kèm thẻ. Thủ công, chỉ đọc: không áp vào DB của dịch vụ. `show_password` bỏ che mật khẩu máy chấm công.
pub fn server_config(conf_path: &str, show_password: bool) -> Result<Value, String> {
    let server = conf_value(conf_path, "server_url").ok_or("edge.conf chưa có server_url")?;
    let token = conf_value(conf_path, "token").ok_or("edge.conf chưa có token")?;
    let base = server.trim_end_matches('/');
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(10)).build();

    let mut cursor = 0_i64;
    let mut changes: Vec<Value> = Vec::new();
    for _ in 0..50 {
        let body = agent
            .get(&format!("{base}/edge/v1/catalog/changes?cursor={cursor}&limit=500"))
            .set("X-Api-Key", &token)
            .call()
            .map_err(|e| match e {
                ureq::Error::Status(code, _) => format!("server trả {code}: khóa API (token) sai hoặc trạm bị tắt"),
                other => format!("không tới được server: {other}"),
            })?
            .into_string()
            .map_err(|e| e.to_string())?;
        let page: Value = serde_json::from_str(&body).map_err(|e| format!("server trả dữ liệu sai định dạng: {e}"))?;
        changes.extend(page["changes"].as_array().cloned().unwrap_or_default());
        cursor = page["next_cursor"].as_i64().unwrap_or(cursor);
        if page["has_more"] != true {
            break;
        }
    }

    // Mỗi thực thể có thể xuất hiện nhiều lần (mỗi lần sửa): lấy bản mới nhất theo seq (đã theo thứ tự tăng dần).
    let mut latest: std::collections::BTreeMap<(String, String), Value> = std::collections::BTreeMap::new();
    for change in changes {
        let key = (change["entity_type"].as_str().unwrap_or("").to_string(), change["entity_id"].as_str().unwrap_or("").to_string());
        latest.insert(key, change);
    }
    let alive = |kind: &str| -> Vec<Value> {
        latest
            .iter()
            .filter(|((entity, _), change)| entity == kind && change["deleted"] != true && change["data"].is_object())
            .map(|(_, change)| {
                let mut data = change["data"].clone();
                data["_version"] = change["version"].clone();
                data
            })
            .collect()
    };
    let mask = |password: &Value| -> Value {
        match password.as_str() {
            Some(text) if !show_password && !text.is_empty() => Value::String("••••••••".to_string()),
            _ => password.clone(),
        }
    };

    let sensors = alive("pump_sensor");
    let terminals = alive("access_terminal");
    let mut pumps = alive("pump");
    pumps.sort_by_key(|p| p["edge_pump_id"].as_i64().unwrap_or(0));
    let pumps: Vec<Value> = pumps
        .into_iter()
        .map(|pump| {
            let number = pump["edge_pump_id"].clone();
            let sensor = sensors.iter().find(|s| s["edge_pump_id"] == number).cloned().unwrap_or(Value::Null);
            let mut terminal = terminals.iter().find(|t| t["edge_pump_id"] == number).cloned().unwrap_or(Value::Null);
            if terminal.is_object() {
                terminal["password"] = mask(&terminal["password"]);
            }
            json!({ "pump": pump, "sensor": sensor, "terminal": terminal })
        })
        .collect();

    let credentials = alive("credential");
    let people = |kind: &str| -> Vec<Value> {
        alive(kind)
            .into_iter()
            .map(|mut person| {
                let id = person["id"].clone();
                let owned: Vec<Value> = credentials
                    .iter()
                    .filter(|c| c["vehicle_id"] == id || c["driver_id"] == id)
                    .map(|c| json!({ "method": c["method"], "external_id": c["external_id"], "status": c["status"], "has_face": c["face_file_id"].is_string() }))
                    .collect();
                person["credentials"] = Value::Array(owned);
                person
            })
            .collect()
    };

    Ok(json!({
        "server": base,
        "cursor": cursor,
        "pumps": pumps,
        "drivers": people("driver"),
        "vehicles": people("vehicle"),
        "counts": {
            "pumps": pumps.len(), "sensors": sensors.len(), "terminals": terminals.len(),
            "drivers": people("driver").len(), "vehicles": people("vehicle").len(), "credentials": credentials.len(),
        },
    }))
}

/// Kiểm tra kết nối tới server: có tới được không, khóa API có hợp lệ không, và server có thay đổi danh mục nào ta chưa kéo.
pub fn cloud_check(conf_path: &str, db_path: Option<&str>) -> Result<Value, String> {
    let server = conf_value(conf_path, "server_url").ok_or("edge.conf chưa có server_url")?;
    let token = conf_value(conf_path, "token").ok_or("edge.conf chưa có token")?;
    let base = server.trim_end_matches('/');
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(5)).build();

    let started = Instant::now();
    let health = agent.get(&format!("{base}/healthz")).call();
    let health_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let reachable = health.is_ok();
    let health_probe = match &health {
        Ok(_) => Probe::Ok,
        Err(ureq::Error::Status(code, _)) => Probe::Status(*code),
        Err(ureq::Error::Transport(t)) => diagnosis::probe_from_transport(t.kind(), t.to_string()),
    };
    let health_error = health.err().map(|e| e.to_string());

    let cursor = db_path
        .and_then(|db| ops::sync_cursor(db).ok().flatten())
        .unwrap_or_else(|| "0".to_string());
    let mut authenticated = false;
    let mut auth_error: Option<String> = None;
    let mut pending_changes: Option<u64> = None;
    let mut server_cursor: Option<i64> = None;
    let mut pending_capped = false;
    let mut station_code: Option<String> = None;
    let mut catalog_probe: Option<Probe> = None;
    if reachable {
        // Kiểm tra khóa bằng /whoami: chỉ đọc, không tải dữ liệu, không làm mới mốc "đồng bộ cuối" của trạm. Backend cũ chưa có (404)
        // thì quay lại cách cũ là hỏi danh mục (lúc đó số "chưa kéo" chỉ đếm được tối đa 500).
        let whoami = agent.get(&format!("{base}/edge/v1/whoami?cursor={cursor}")).set("X-Api-Key", &token).call();
        let result = match whoami {
            Err(ureq::Error::Status(404, _)) => agent
                .get(&format!("{base}/edge/v1/catalog/changes?cursor={cursor}&limit=500"))
                .set("X-Api-Key", &token)
                .call()
                .map(|response| (response, false)),
            other => other.map(|response| (response, true)),
        };
        match result {
            Ok((response, is_whoami)) => {
                authenticated = true;
                catalog_probe = Some(Probe::Ok);
                if let Ok(body) = response.into_string()
                    && let Ok(parsed) = serde_json::from_str::<Value>(&body)
                {
                    if is_whoami {
                        pending_changes = parsed["pending_changes"].as_u64();
                        server_cursor = parsed["server_cursor"].as_i64();
                        pending_capped = parsed["pending_capped"].as_bool().unwrap_or(false);
                        station_code = parsed["station_code"].as_str().map(str::to_string);
                    } else {
                        pending_changes = parsed["changes"].as_array().map(|c| c.len() as u64);
                        server_cursor = parsed["next_cursor"].as_i64();
                        pending_capped = parsed["has_more"].as_bool().unwrap_or(false);
                    }
                }
            }
            Err(ureq::Error::Status(code, _)) => {
                auth_error = Some(format!("server trả {code}"));
                catalog_probe = Some(Probe::Status(code));
            }
            Err(error) => {
                auth_error = Some(error.to_string());
                catalog_probe = Some(match &error {
                    ureq::Error::Transport(t) => diagnosis::probe_from_transport(t.kind(), t.to_string()),
                    ureq::Error::Status(code, _) => Probe::Status(*code),
                });
            }
        }
    }
    Ok(json!({
        "server": base,
        "reachable": reachable,
        "health_ms": health_ms,
        "health_error": health_error,
        "authenticated": authenticated,
        "auth_error": auth_error,
        "local_cursor": cursor,
        "server_cursor": server_cursor,
        "pending_changes": pending_changes,
        "pending_capped": pending_capped,
        "station_code": station_code,
        "diagnosis": diagnosis::diagnose(&health_probe, catalog_probe.as_ref()).to_json(),
        "key_tail": diagnosis::key_tail(&token),
        "service_errors": diagnosis::server_errors_in_log(&log_tail(conf_path, 300).unwrap_or_default(), 3),
    }))
}

/// Máy chấm công có mở được kết nối TCP không (thăm dò nhanh, không đăng nhập).
fn tcp_reachable(host: &str, port: i64) -> bool {
    use std::net::ToSocketAddrs;
    let Ok(port) = u16::try_from(port) else { return false };
    let Ok(mut addrs) = (host, port).to_socket_addrs() else { return false };
    addrs.any(|addr| std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(1200)).is_ok())
}

/// Một cái nhìn cho tab Dịch vụ và Dashboard: từng trụ (bộ số, máy chấm công có tới được không, đã đẩy danh mục xuống máy chưa),
/// dữ liệu local, dữ liệu trên server, đã đồng bộ chưa. Mật khẩu không bao giờ có trong kết quả.
pub fn sync_overview(conf_path: &str, db_path: &str) -> Result<Value, String> {
    let local = ops::sync_local(db_path)?;
    let pumps = ops::pumps_overview(db_path)?;
    let runtime = pump_runtime(conf_path);

    // Thăm dò các máy chấm công song song để không chờ lâu.
    let reachable: Vec<bool> = std::thread::scope(|scope| {
        let handles: Vec<_> = pumps
            .iter()
            .map(|pump| {
                let host = pump["terminal_host"].as_str().unwrap_or("").to_string();
                let port = pump["terminal_port"].as_i64().unwrap_or(80);
                scope.spawn(move || !host.is_empty() && tcp_reachable(&host, port))
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap_or(false)).collect()
    });

    let sync_count = |terminal: &str, state: &str| -> i64 {
        local["terminal_sync"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|row| row["terminal_id"] == terminal && row["state"] == state)
            .map(|row| row["n"].as_i64().unwrap_or(0))
            .sum()
    };
    let devices: Vec<Value> = pumps
        .iter()
        .zip(reachable)
        .map(|(pump, terminal_up)| {
            let id = pump["id"].as_i64().unwrap_or(0);
            let terminal_id = pump["terminal_id"].as_str().unwrap_or("");
            let (state, mut note) = runtime.get(&id).cloned().unwrap_or_else(|| ("chưa rõ".to_string(), String::new()));
            // Cảnh báo về máy chấm công thuộc thẻ máy chấm công, không phải bộ số.
            if note.contains("máy chấm công") || note.contains("luồng sự kiện") {
                note.clear();
            }
            let last_error = local["terminal_errors"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|row| row["terminal_id"] == terminal_id)
                .and_then(|row| row["last_error"].as_str().map(str::to_string));
            json!({
                "id": id,
                "name": pump["name"],
                "enabled": pump["enabled"],
                "sales_today": pump["sales_today"],
                "ml_today": pump["ml_today"],
                "sensor": { "com_port": pump["com_port"], "serial": pump["sensor_serial"], "state": state, "note": note },
                "terminal": {
                    "id": terminal_id, "host": pump["terminal_host"], "port": pump["terminal_port"], "reachable": terminal_up,
                    "synced": sync_count(terminal_id, "synced"), "pending": sync_count(terminal_id, "pending"),
                    "failed": sync_count(terminal_id, "failed") + sync_count(terminal_id, "dead"), "last_error": last_error,
                },
            })
        })
        .collect();

    // Phía server: kết nối và danh mục đang có (đã che mật khẩu).
    let check = cloud_check(conf_path, Some(db_path)).unwrap_or_else(|e| json!({ "reachable": false, "health_error": e }));
    let catalog = if check["authenticated"] == true { server_config(conf_path, false).ok() } else { None };
    let mut server_people: Vec<(&str, String)> = Vec::new();
    if let Some(catalog) = &catalog {
        for kind in ["drivers", "vehicles"] {
            for person in catalog[kind].as_array().into_iter().flatten() {
                server_people.push((kind, person["code"].as_str().unwrap_or("").to_string()));
            }
        }
    }
    // Máy không tới được thì các mục của máy đó đang CHỜ máy sống lại, không tính là lỗi của người hay xe.
    let offline: std::collections::HashSet<&str> = devices
        .iter()
        .filter(|d| d["terminal"]["reachable"] == false)
        .filter_map(|d| d["terminal"]["id"].as_str())
        .collect();
    let people: Vec<Value> = local["people"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|mut person| {
            let kind = if person["kind"] == "driver" { "drivers" } else { "vehicles" };
            let code = person["code"].as_str().unwrap_or("").to_string();
            person["on_server"] = json!(server_people.iter().any(|(k, c)| *k == kind && *c == code));
            let (mut waiting_offline, mut rejected) = (0, 0);
            for row in local["unsynced_party"].as_array().into_iter().flatten().filter(|r| r["party_id"] == person["id"]) {
                if offline.contains(row["terminal_id"].as_str().unwrap_or("")) {
                    waiting_offline += 1;
                } else if row["state"] == "failed" || row["state"] == "dead" {
                    rejected += 1;
                }
            }
            person["terminals_offline"] = json!(waiting_offline);
            person["terminals_failed"] = json!(rejected);
            person
        })
        .collect();

    Ok(json!({
        "check": check,
        "server_counts": catalog.as_ref().map(|c| c["counts"].clone()),
        "devices": devices,
        "local": {
            "counts": local["counts"], "cursor": local["cursor"], "outbox": local["outbox"],
            "people": people, "sales": local["sales"],
        },
    }))
}
