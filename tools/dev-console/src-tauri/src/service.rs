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

use crate::ops;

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

/// Tệp chạy của `edge-service` (bản mới nhất trong `target/release` hoặc `target/debug`).
fn find_exe() -> Option<PathBuf> {
    let root = project_root()?;
    ["release", "debug"]
        .iter()
        .map(|profile| root.join("target").join(profile).join("edge-service.exe"))
        .filter(|path| path.exists())
        .max_by_key(|path| std::fs::metadata(path).and_then(|m| m.modified()).ok())
}

fn pid_alive(pid: u32) -> bool {
    Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).contains(&pid.to_string()))
        .unwrap_or(false)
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
        "station_id": conf_value(conf_path, "station_id"),
        "cloud": conf_value(conf_path, "cloud").unwrap_or_else(|| "mock".to_string()),
        "catalog_file": conf_value(conf_path, "catalog_file"),
    })
}

/// Biên dịch `edge-service` (khi chưa có tệp chạy). Trả nhật ký biên dịch rút gọn.
fn build() -> Result<(), String> {
    let root = project_root().ok_or("không tìm thấy gốc dự án để biên dịch edge-service")?;
    let output = Command::new("cargo")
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
    std::fs::create_dir_all(&dir).map_err(|e| format!("không tạo được thư mục dữ liệu: {e}"))?;
    let exe = match find_exe() {
        Some(exe) => exe,
        None => {
            build()?;
            find_exe().ok_or("biên dịch xong nhưng không thấy edge-service.exe")?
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
    let _ = Command::new("taskkill").args(["/PID", &pid.to_string(), "/F"]).output();
    let _ = std::fs::remove_file(dir.join("stop.flag"));
    if let Ok(mut guard) = SPAWNED.lock() {
        *guard = None;
    }
    Ok(json!({ "pid": pid, "how": "ép tắt (quá hạn chờ dừng êm)" }))
}

/// `lines` dòng cuối của nhật ký dịch vụ.
pub fn log_tail(conf_path: &str, lines: usize) -> Result<Vec<String>, String> {
    let path = data_dir(conf_path)?.join("service.log");
    let text = std::fs::read_to_string(&path).map_err(|_| "chưa có nhật ký (dịch vụ chưa được bật từ công cụ này)".to_string())?;
    let all: Vec<&str> = text.lines().collect();
    let skip = all.len().saturating_sub(lines);
    Ok(all[skip..].iter().map(|line| (*line).to_string()).collect())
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
    let health_error = health.err().map(|e| e.to_string());

    let cursor = db_path
        .and_then(|db| ops::sync_cursor(db).ok().flatten())
        .unwrap_or_else(|| "0".to_string());
    let mut authenticated = false;
    let mut auth_error: Option<String> = None;
    let mut pending_changes: Option<u64> = None;
    let mut server_cursor: Option<i64> = None;
    if reachable {
        match agent
            .get(&format!("{base}/edge/v1/catalog/changes?cursor={cursor}&limit=500"))
            .set("X-Api-Key", &token)
            .call()
        {
            Ok(response) => {
                authenticated = true;
                if let Ok(body) = response.into_string()
                    && let Ok(parsed) = serde_json::from_str::<Value>(&body)
                {
                    pending_changes = parsed["changes"].as_array().map(|c| c.len() as u64);
                    server_cursor = parsed["next_cursor"].as_i64();
                }
            }
            Err(ureq::Error::Status(code, _)) => auth_error = Some(format!("server trả {code}: khóa API (token) sai hoặc trạm bị tắt")),
            Err(error) => auth_error = Some(error.to_string()),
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
    }))
}
