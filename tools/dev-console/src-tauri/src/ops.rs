//! Các thao tác của dev-console, dùng chung cho giao diện Tauri (`main.rs`) và máy chủ MCP (`bin/dev_mcp.rs`).
//! Mỗi hàm nhận và trả dữ liệu thuần (serde), lỗi là chuỗi cho người đọc.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use adapter_cloud_http::{Catalog, PersonEntry, PersonKind, SensorEntry, TerminalEntry};
use adapter_hikvision::{
    BeepAudio, Body, HikvisionAnnouncer, HikvisionTerminalAdmin, Http, HttpMethod, HttpRequest,
    UreqHttp, UreqImageFetcher,
};
use adapter_montech_serial::{MontechPumpDriver, SerialTransport};
use base64::Engine;
use serde::Serialize;
use serde_json::{Value, json};
use station_core::{DurationMs, PumpId, TerminalId, TimeMs};
use station_ports::announcer::{Announcer, Prompt};
use station_ports::clock::Clock;
use station_ports::pump_driver::{DriverCommand, DriverReply, PumpDriver};
use station_ports::terminal_admin::TerminalAdmin;

use crate::logic;

/// Múi giờ của máy chấm công và của trạm: Việt Nam, UTC+7.
const UTC_OFFSET_MINUTES: i32 = 420;

struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> TimeMs {
        TimeMs(now_ms())
    }
}

fn now_ms() -> u64 {
    let millis = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    u64::try_from(millis).unwrap_or(u64::MAX)
}

/// Kết quả một bước đẩy xuống một máy.
#[derive(Serialize)]
pub struct StepOutcome {
    /// Mã máy.
    pub terminal: String,
    /// Bước.
    pub step: String,
    /// Thành công hay không.
    pub ok: bool,
    /// Lý do lỗi.
    pub error: Option<String>,
}

/// Ảnh để xem trước.
#[derive(Serialize)]
pub struct ImagePreview {
    /// Ảnh dạng data URL.
    pub data_url: String,
    /// Dung lượng.
    pub kilobytes: usize,
    /// Cảnh báo.
    pub warnings: Vec<String>,
}

/// Trạng thái đọc từ bộ số.
#[derive(Serialize)]
pub struct PumpReading {
    /// Trạng thái vật lý.
    pub state: String,
    /// Lượng đã bơm (ml).
    pub dispensed_ml: i64,
    /// Số thứ tự lần bơm.
    pub sale_seq: u32,
}

// ---------- catalog ----------

/// Đọc catalog (chưa có tệp thì catalog rỗng).
pub fn load_catalog(path: &str) -> Result<Catalog, String> {
    logic::read_catalog(Path::new(path))
}

/// Lưu catalog, trả revision mới.
pub fn save_catalog(path: &str, catalog: Catalog) -> Result<u64, String> {
    logic::write_catalog(Path::new(path), catalog)
}

/// Mã tiếp theo cho một loại.
pub fn next_code(catalog: &Catalog, kind: PersonKind) -> String {
    logic::next_code(&catalog.people, kind)
}

/// Xem trước ảnh mặt.
pub fn image_preview(path: &str) -> Result<ImagePreview, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("không đọc được {path}: {e}"))?;
    let mime = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) { "image/png" } else { "image/jpeg" };
    Ok(ImagePreview {
        data_url: format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)),
        kilobytes: bytes.len() / 1024,
        warnings: logic::image_warnings(&bytes),
    })
}

// ---------- thiết bị ----------

/// Cổng COM có trên máy.
pub fn list_serial_ports() -> Vec<String> {
    serialport::available_ports().map(|ports| ports.into_iter().map(|p| p.port_name).collect()).unwrap_or_default()
}

fn admin_for(terminal: &TerminalEntry) -> Result<(TerminalId, HikvisionTerminalAdmin), String> {
    let id = TerminalId::new(terminal.id.clone());
    let http: Arc<dyn Http> = Arc::new(UreqHttp::new(logic::endpoint(terminal)?));
    let mut connections = HashMap::new();
    connections.insert(id.clone(), http);
    Ok((id, HikvisionTerminalAdmin::new(connections, Arc::new(UreqImageFetcher), UTC_OFFSET_MINUTES)))
}

/// Đọc `deviceInfo` của máy chấm công.
pub fn test_terminal(terminal: &TerminalEntry) -> Result<logic::DeviceInfo, String> {
    let http = UreqHttp::new(logic::endpoint(terminal)?);
    let request = HttpRequest {
        method: HttpMethod::Get,
        path: "/ISAPI/System/deviceInfo".to_string(),
        body: Body::Empty,
        timeout: DurationMs(5_000),
    };
    let response = http.send(&request).map_err(|e| e.to_string())?;
    match response.status {
        200..=299 => Ok(logic::parse_device_info(&String::from_utf8_lossy(&response.body))),
        401 => Err("sai tên đăng nhập hoặc mật khẩu (HTTP 401)".to_string()),
        status => Err(format!("máy trả HTTP {status}")),
    }
}

/// Phát tiếng bíp ra loa máy.
pub fn beep_terminal(terminal: &TerminalEntry) -> Result<(), String> {
    let http: Arc<dyn Http> = Arc::new(UreqHttp::new(logic::endpoint(terminal)?));
    let mut pumps = HashMap::new();
    pumps.insert(PumpId(0), http);
    HikvisionAnnouncer::new(pumps, Arc::new(BeepAudio)).announce(PumpId(0), Prompt::Ready).map_err(|e| e.to_string())
}

/// Chạy các bước trên từng máy. Bước lỗi dừng các bước còn lại trên CÙNG máy; máy khác vẫn chạy.
pub fn run_person_steps(person: &PersonEntry, terminals: &[TerminalEntry], remove: bool) -> Vec<StepOutcome> {
    let steps = if remove { logic::removal_plan(person) } else { logic::push_plan(person) };
    let mut outcomes = Vec::new();
    for terminal in terminals {
        let (id, admin) = match admin_for(terminal) {
            Ok(pair) => pair,
            Err(error) => {
                outcomes.push(StepOutcome { terminal: terminal.id.clone(), step: "kết nối".to_string(), ok: false, error: Some(error) });
                continue;
            }
        };
        for step in &steps {
            let result = admin.apply(&id, &step.command);
            let failed = result.is_err();
            outcomes.push(StepOutcome {
                terminal: terminal.id.clone(),
                step: step.label.clone(),
                ok: result.is_ok(),
                error: result.err().map(|e| e.to_string()),
            });
            if failed {
                break;
            }
        }
    }
    outcomes
}

/// Đọc trạng thái bộ số qua RS-485 (chỉ đọc).
pub fn read_pump_status(sensor: &SensorEntry) -> Result<PumpReading, String> {
    let transport = SerialTransport::open(&sensor.com_port, sensor.baud).map_err(|e| e.to_string())?;
    let mut driver = MontechPumpDriver::new(transport, sensor.serial, Arc::new(SystemClock));
    match driver.send(DriverCommand::ReadStatus).map_err(|e| e.to_string())? {
        DriverReply::Status { state, dispensed, sale_seq } => Ok(PumpReading {
            state: format!("{state:?}"),
            dispensed_ml: i64::try_from(dispensed.0).unwrap_or(i64::MAX),
            sale_seq,
        }),
        other => Err(format!("bộ số trả phản hồi không mong đợi: {other:?}")),
    }
}

// ---------- cấu hình edge-service (edge.conf) ----------

/// Các khóa của `edge.conf`, theo thứ tự ghi ra, kèm chú thích.
const EDGE_KEYS: [(&str, &str); 9] = [
    ("server_url", "địa chỉ server (bắt buộc)"),
    ("station_id", "mã trạm (bắt buộc)"),
    ("token", "token server (bắt buộc)"),
    ("data_dir", "thư mục dữ liệu (bắt buộc)"),
    ("catalog_file", "tệp catalog thay server khi dev"),
    ("cloud", "http = nói chuyện với server thật, mock = dữ liệu giả"),
    ("max_limit_ml", "lượng cài đặt mỗi lần mở khóa (ml)"),
    ("step_interval_ms", "nhịp điều phối (ms)"),
    ("utc_offset_min", "múi giờ của máy chấm công (phút)"),
];

/// Đọc `edge.conf` thành danh sách khóa-giá trị theo thứ tự chuẩn; khóa chưa có thì giá trị rỗng.
pub fn read_edge_conf(path: &str) -> Result<Vec<Value>, String> {
    let mut values: HashMap<String, String> = HashMap::new();
    if Path::new(path).exists() {
        let text = std::fs::read_to_string(path).map_err(|e| format!("không đọc được {path}: {e}"))?;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((key, value)) = line.split_once('=') {
                // Bỏ chú thích cuối dòng (sau " #").
                let value = value.split(" #").next().unwrap_or("").trim();
                values.insert(key.trim().to_string(), value.to_string());
            }
        }
    }
    Ok(EDGE_KEYS
        .iter()
        .map(|(key, note)| json!({ "key": key, "note": note, "value": values.get(*key).cloned().unwrap_or_default() }))
        .collect())
}

/// Ghi `edge.conf` từ các cặp khóa-giá trị (bỏ khóa rỗng).
pub fn write_edge_conf(path: &str, pairs: &[(String, String)]) -> Result<(), String> {
    let mut text = String::from("# edge.conf: do dev-console ghi\n");
    for (key, note) in EDGE_KEYS {
        let value = pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.trim()).unwrap_or("");
        if !value.is_empty() {
            text.push_str(&format!("{key} = {value}   # {note}\n"));
        }
    }
    std::fs::write(path, text).map_err(|e| format!("không ghi được {path}: {e}"))
}

// ---------- DB (chỉ đọc) ----------

fn open_db(path: &str) -> Result<rusqlite::Connection, String> {
    rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("không mở được {path}: {e}"))
}

fn query_rows(conn: &rusqlite::Connection, sql: &str, params: &[&dyn rusqlite::ToSql]) -> Result<Vec<Value>, String> {
    let mut statement = conn.prepare(sql).map_err(|e| format!("{e}: {sql}"))?;
    let columns: Vec<String> = statement.column_names().iter().map(|c| (*c).to_string()).collect();
    let rows = statement
        .query_map(params, |row| {
            let mut object = serde_json::Map::new();
            for (index, name) in columns.iter().enumerate() {
                let value = match row.get_ref(index)? {
                    rusqlite::types::ValueRef::Null => Value::Null,
                    rusqlite::types::ValueRef::Integer(n) => json!(n),
                    rusqlite::types::ValueRef::Real(n) => json!(n),
                    rusqlite::types::ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                    rusqlite::types::ValueRef::Blob(b) => json!(format!("<{} byte>", b.len())),
                };
                object.insert(name.clone(), value);
            }
            Ok(Value::Object(object))
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
}

/// Mili giây của 00:00 hôm nay theo giờ trạm.
fn day_start_ms(now: u64) -> u64 {
    let offset = u64::try_from(UTC_OFFSET_MINUTES).unwrap_or(0) * 60 * 1000;
    let day = 86_400_000;
    ((now + offset) / day) * day - offset
}

/// Tổng quan DB: số lượng, đồng bộ xuống máy, lỗi, phiên, giao dịch, nhật ký.
pub fn db_overview(path: &str) -> Result<Value, String> {
    let conn = open_db(path)?;
    Ok(json!({
        "counts": query_rows(&conn, "SELECT 'trụ' AS bảng, COUNT(*) AS số FROM pump UNION ALL SELECT 'máy chấm công', COUNT(*) FROM terminal UNION ALL SELECT 'người và xe', COUNT(*) FROM party UNION ALL SELECT 'thẻ, mặt', COUNT(*) FROM credential UNION ALL SELECT 'phiên đổ', COUNT(*) FROM fuel_session UNION ALL SELECT 'giao dịch', COUNT(*) FROM sale UNION ALL SELECT 'nhật ký xác thực', COUNT(*) FROM auth_log UNION ALL SELECT 'outbox chờ gửi', COUNT(*) FROM outbox WHERE status = 'pending'", &[])?,
        "terminal_sync": query_rows(&conn, "SELECT terminal_id, kind, state, COUNT(*) AS số FROM terminal_sync GROUP BY terminal_id, kind, state ORDER BY terminal_id, kind, state", &[])?,
        "terminal_sync_errors": query_rows(&conn, "SELECT terminal_id, kind, ref_id, attempts, last_error FROM terminal_sync WHERE state IN ('failed','dead') ORDER BY updated_at DESC LIMIT 20", &[])?,
        "auth_log": query_rows(&conn, "SELECT * FROM auth_log ORDER BY id DESC LIMIT 50", &[])?,
    }))
}

/// Các trụ dịch vụ đang xử lý (đọc từ DB của nó): tên, bật hay tắt, bộ số (cổng COM, serial), máy chấm công (địa chỉ),
/// phiên gần nhất và số lượt hôm nay. Tình trạng chạy ghép thêm từ nhật ký ở `service::pump_runtime`.
pub fn pumps_overview(path: &str) -> Result<Vec<Value>, String> {
    let conn = open_db(path)?;
    let since = i64::try_from(day_start_ms(now_ms())).unwrap_or(0);
    let since_param: &dyn rusqlite::ToSql = &since;
    query_rows(
        &conn,
        "SELECT p.id, p.name, p.enabled, s.com_port, s.serial AS sensor_serial, s.baud, t.id AS terminal_id, t.host AS terminal_host, t.port AS terminal_port,
            (SELECT f.state FROM fuel_session f WHERE f.pump_id = p.id ORDER BY f.id DESC LIMIT 1) AS last_state,
            (SELECT f.state_changed_at FROM fuel_session f WHERE f.pump_id = p.id ORDER BY f.id DESC LIMIT 1) AS last_state_at,
            (SELECT COUNT(*) FROM fuel_session f JOIN sale a ON a.session_id = f.id WHERE f.pump_id = p.id AND a.finished_at >= ?1) AS sales_today,
            (SELECT COALESCE(SUM(a.pumped_ml), 0) FROM fuel_session f JOIN sale a ON a.session_id = f.id WHERE f.pump_id = p.id AND a.finished_at >= ?1) AS ml_today
         FROM pump p LEFT JOIN sensor s ON s.pump_id = p.id LEFT JOIN terminal t ON t.pump_id = p.id ORDER BY p.id",
        &[since_param],
    )
}

/// Cursor danh mục đã kéo từ server (chuỗi mờ), `None` nếu chưa kéo lần nào.
pub fn sync_cursor(path: &str) -> Result<Option<String>, String> {
    let conn = open_db(path)?;
    Ok(query_rows(&conn, "SELECT cursor FROM sync_cursor WHERE source = 'cloud'", &[])?
        .first()
        .and_then(|row| row["cursor"].as_str().map(str::to_string)))
}

/// Đồng bộ với server: cursor, số dòng outbox theo trạng thái và các dòng gần nhất (kèm lỗi), đồng bộ xuống máy chấm công.
pub fn outbox_overview(path: &str) -> Result<Value, String> {
    let conn = open_db(path)?;
    Ok(json!({
        "cursor": query_rows(&conn, "SELECT cursor, updated_at FROM sync_cursor WHERE source = 'cloud'", &[])?.first().cloned().unwrap_or(Value::Null),
        "by_status": query_rows(&conn, "SELECT status, COUNT(*) AS số FROM outbox GROUP BY status", &[])?,
        "recent": query_rows(&conn, "SELECT id, idempotency_key, topic, status, attempts, last_error, created_at, sent_at, next_attempt_at FROM outbox ORDER BY id DESC LIMIT 30", &[])?,
        "terminal_sync": query_rows(&conn, "SELECT state, COUNT(*) AS số FROM terminal_sync GROUP BY state ORDER BY state", &[])?,
        "terminal_sync_errors": query_rows(&conn, "SELECT terminal_id, kind, ref_id, attempts, last_error FROM terminal_sync WHERE state IN ('failed','dead') ORDER BY updated_at DESC LIMIT 10", &[])?,
    }))
}

/// Gửi lại outbox ngay: dòng `dead` về `pending` (luật của DB cho phép, do người vận hành bấm), dòng chờ thì đến hạn ngay.
/// `id` rỗng là tất cả. Trả số dòng đã đổi. Dòng `sent` không đụng tới (trạng thái cuối).
pub fn outbox_retry(path: &str, id: Option<i64>) -> Result<usize, String> {
    let conn = rusqlite::Connection::open(path).map_err(|e| format!("không mở được {path}: {e}"))?;
    conn.busy_timeout(std::time::Duration::from_secs(5)).map_err(|e| e.to_string())?;
    let now = i64::try_from(now_ms()).unwrap_or(0);
    conn.execute(
        "UPDATE outbox SET status = 'pending', next_attempt_at = ?1 WHERE status IN ('pending','dead') AND (?2 IS NULL OR id = ?2)",
        rusqlite::params![now, id],
    )
    .map_err(|e| e.to_string())
}

/// Dashboard: từng trụ (phiên mới nhất, thống kê hôm nay), tổng hôm nay, đồng bộ, outbox, phiên đang chạy.
pub fn dashboard(path: &str) -> Result<Value, String> {
    let conn = open_db(path)?;
    let now = now_ms();
    let since = i64::try_from(day_start_ms(now)).unwrap_or(0);
    let since_param: &dyn rusqlite::ToSql = &since;
    let pumps = query_rows(
        &conn,
        "SELECT p.id, p.name, p.enabled, s.serial AS sensor_serial, s.com_port, t.id AS terminal_id, t.host AS terminal_host,
            (SELECT f.id FROM fuel_session f WHERE f.pump_id = p.id ORDER BY f.id DESC LIMIT 1) AS last_session_id,
            (SELECT f.state FROM fuel_session f WHERE f.pump_id = p.id ORDER BY f.id DESC LIMIT 1) AS last_state,
            (SELECT f.state_changed_at FROM fuel_session f WHERE f.pump_id = p.id ORDER BY f.id DESC LIMIT 1) AS last_state_at,
            (SELECT COUNT(*) FROM fuel_session f JOIN sale a ON a.session_id = f.id WHERE f.pump_id = p.id AND a.finished_at >= ?1) AS sales_today,
            (SELECT COALESCE(SUM(a.pumped_ml), 0) FROM fuel_session f JOIN sale a ON a.session_id = f.id WHERE f.pump_id = p.id AND a.finished_at >= ?1) AS ml_today
         FROM pump p LEFT JOIN sensor s ON s.pump_id = p.id LEFT JOIN terminal t ON t.pump_id = p.id ORDER BY p.id",
        &[since_param],
    )?;
    let today = query_rows(
        &conn,
        "SELECT COUNT(*) AS sales, COALESCE(SUM(pumped_ml), 0) AS ml FROM sale WHERE finished_at >= ?1",
        &[since_param],
    )?;
    Ok(json!({
        "now_ms": now,
        "pumps": pumps,
        "today": today.first().cloned().unwrap_or(Value::Null),
        "sessions_today_by_state": query_rows(&conn, "SELECT state, COUNT(*) AS số FROM fuel_session WHERE paired_at >= ?1 GROUP BY state ORDER BY state", &[since_param])?,
        "active_sessions": query_rows(&conn, "SELECT f.id, f.pump_name, f.state, f.paired_at, d.name AS driver, v.name AS vehicle, v.plate FROM fuel_session f LEFT JOIN party d ON d.id = f.driver_id LEFT JOIN party v ON v.id = f.vehicle_id WHERE f.state IN ('paired','unlocking','ready','pumping') ORDER BY f.id DESC", &[])?,
        "terminal_sync": query_rows(&conn, "SELECT terminal_id, state, COUNT(*) AS số FROM terminal_sync GROUP BY terminal_id, state ORDER BY terminal_id, state", &[])?,
        "outbox": query_rows(&conn, "SELECT status, COUNT(*) AS số FROM outbox GROUP BY status", &[])?,
        "recent_rejects": query_rows(&conn, "SELECT at_ms, pump_id, method, external_id, party_name, reason FROM auth_log WHERE decision = 'reject' ORDER BY id DESC LIMIT 10", &[])?,
    }))
}

/// Danh sách phiên đổ (mới nhất trước), lọc theo trụ và trạng thái (rỗng = tất cả).
pub fn session_list(path: &str, pump_id: Option<i64>, state: Option<String>, limit: i64) -> Result<Vec<Value>, String> {
    let conn = open_db(path)?;
    let pump = pump_id.unwrap_or(-1);
    let state = state.unwrap_or_default();
    query_rows(
        &conn,
        "SELECT f.id, f.pump_id, f.pump_name, f.state, f.paired_at, f.closed_at,
                d.code AS driver_code, d.name AS driver, v.code AS vehicle_code, v.name AS vehicle, v.plate,
                a.pumped_ml, a.seq AS sale_seq
         FROM fuel_session f
         LEFT JOIN party d ON d.id = f.driver_id LEFT JOIN party v ON v.id = f.vehicle_id
         LEFT JOIN sale a ON a.session_id = f.id
         WHERE (?1 < 0 OR f.pump_id = ?1) AND (?2 = '' OR f.state = ?2)
         ORDER BY f.id DESC LIMIT ?3",
        &[&pump, &state, &limit.clamp(1, 500)],
    )
}

/// Chi tiết một phiên: thông tin, người, thẻ đã dùng, lịch sử đổi trạng thái, giao dịch, nhật ký xác thực của phiên.
pub fn session_detail(path: &str, session_id: i64) -> Result<Value, String> {
    let conn = open_db(path)?;
    let session = query_rows(
        &conn,
        "SELECT f.*, d.code AS driver_code, d.name AS driver_name, v.code AS vehicle_code, v.name AS vehicle_name, v.plate AS vehicle_plate,
                dc.method AS driver_method, dc.external_id AS driver_credential, vc.method AS vehicle_method, vc.external_id AS vehicle_credential
         FROM fuel_session f
         LEFT JOIN party d ON d.id = f.driver_id LEFT JOIN party v ON v.id = f.vehicle_id
         LEFT JOIN credential dc ON dc.id = f.driver_cred_id LEFT JOIN credential vc ON vc.id = f.vehicle_cred_id
         WHERE f.id = ?1",
        &[&session_id],
    )?;
    let Some(session) = session.into_iter().next() else {
        return Err(format!("không có phiên {session_id}"));
    };
    Ok(json!({
        "session": session,
        "events": query_rows(&conn, "SELECT at_ms, from_state, to_state FROM session_event WHERE session_id = ?1 ORDER BY id", &[&session_id])?,
        "sale": query_rows(&conn, "SELECT * FROM sale WHERE session_id = ?1", &[&session_id])?.into_iter().next(),
        "auth_log": query_rows(&conn, "SELECT at_ms, kind, method, external_id, party_name, decision, reason, detail FROM auth_log WHERE session_id = ?1 ORDER BY id", &[&session_id])?,
    }))
}

/// Các đường dẫn dev tìm thấy tự động.
#[derive(Serialize, Default)]
pub struct Discovered {
    /// Tệp catalog.
    pub catalog: Option<String>,
    /// Tệp edge.conf.
    pub edge_conf: Option<String>,
    /// DB của edge-service.
    pub db: Option<String>,
}

/// Tìm thư mục `dev/` của dự án (đi ngược từ tệp exe và thư mục hiện tại), rồi suy ra catalog, edge.conf và DB (`data_dir` trong edge.conf).
pub fn discover() -> Discovered {
    let mut starts = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        starts.push(exe);
    }
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }
    for start in starts {
        for dir in start.ancestors() {
            let dev = dir.join("dev");
            if !dev.join("catalog.json").exists() && !dev.join("edge.conf").exists() && !dev.join("edge-local.conf").exists() {
                continue;
            }
            let file = |name: &str| dev.join(name).exists().then(|| dev.join(name).to_string_lossy().into_owned());
            // edge-local.conf nối với backend chạy trên máy này; ưu tiên hơn edge.conf (catalog tệp).
            let edge_conf = file("edge-local.conf").or_else(|| file("edge.conf"));
            // DB nằm ở `data_dir` của edge.conf; không có thì mặc định `dev/data`.
            let data_dir = edge_conf
                .as_deref()
                .and_then(|p| read_edge_conf(p).ok())
                .and_then(|rows| rows.iter().find(|r| r["key"] == "data_dir").and_then(|r| r["value"].as_str().map(str::to_string)))
                .filter(|d| !d.is_empty())
                .map_or_else(|| dev.join("data"), std::path::PathBuf::from);
            let db = data_dir.join("edge.db");
            return Discovered {
                catalog: file("catalog.json"),
                edge_conf,
                db: db.exists().then(|| db.to_string_lossy().into_owned()),
            };
        }
    }
    Discovered::default()
}
