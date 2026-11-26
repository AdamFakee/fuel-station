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
const EDGE_KEYS: [(&str, &str); 8] = [
    ("server_url", "địa chỉ server (bắt buộc)"),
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

/// Mật khẩu chỉ lộ 3 ký tự cuối (xxxx123) để đối chiếu khi hỗ trợ từ xa; bản đầy đủ không bao giờ rời khỏi lớp Rust.
fn password_hint(password: &str) -> String {
    let chars: Vec<char> = password.chars().collect();
    if chars.is_empty() {
        return String::new();
    }
    if chars.len() <= 3 {
        return "xxxx".to_string();
    }
    format!("xxxx{}", chars[chars.len() - 3..].iter().collect::<String>())
}

/// Chi tiết một trụ để hỗ trợ từ xa: cấu hình bộ số và máy chấm công (mật khẩu bị che), hàng đợi đẩy xuống máy, lỗi và các phiên gần nhất.
pub fn pump_detail(path: &str, pump_id: i64) -> Result<Value, String> {
    let conn = open_db(path)?;
    let pump = query_rows(&conn, "SELECT id, name, note, enabled, version, updated_at FROM pump WHERE id = ?1", &[&pump_id])?
        .into_iter()
        .next()
        .ok_or_else(|| format!("không có trụ {pump_id}"))?;
    let sensor = query_rows(&conn, "SELECT serial, com_port, baud, version FROM sensor WHERE pump_id = ?1", &[&pump_id])?.into_iter().next();
    let terminal = query_rows(&conn, "SELECT id, host, port, https, username, password, version, updated_at FROM terminal WHERE pump_id = ?1", &[&pump_id])?
        .into_iter()
        .next()
        .map(|mut row| {
            let hint = password_hint(row["password"].as_str().unwrap_or(""));
            row.as_object_mut().map(|o| o.remove("password"));
            row["password_hint"] = Value::String(hint);
            row
        });
    let terminal_id = terminal.as_ref().and_then(|t| t["id"].as_str()).unwrap_or("").to_string();
    let queue = query_rows(&conn, "SELECT kind, state, COUNT(*) AS n FROM terminal_sync WHERE terminal_id = ?1 GROUP BY kind, state ORDER BY kind, state", &[&terminal_id])?;
    let errors = query_rows(
        &conn,
        "SELECT kind, ref_id, state, attempts, last_error FROM terminal_sync WHERE terminal_id = ?1 AND state IN ('failed','dead') ORDER BY updated_at DESC LIMIT 10",
        &[&terminal_id],
    )?;
    let sessions = query_rows(
        &conn,
        "SELECT f.id, f.state, f.state_changed_at, a.pumped_ml, d.name AS driver, v.plate AS plate
         FROM fuel_session f LEFT JOIN sale a ON a.session_id = f.id
         LEFT JOIN party d ON d.id = f.driver_id LEFT JOIN party v ON v.id = f.vehicle_id
         WHERE f.pump_id = ?1 ORDER BY f.id DESC LIMIT 5",
        &[&pump_id],
    )?;
    Ok(json!({ "pump": pump, "sensor": sensor, "terminal": terminal, "queue": queue, "errors": errors, "sessions": sessions }))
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

/// Dữ liệu LOCAL của dịch vụ (trong SQLite) để so với server: số lượng, người và xe kèm trạng thái đẩy xuống máy chấm công,
/// giao dịch gần nhất kèm đã gửi lên server chưa, cursor danh mục.
pub fn sync_local(path: &str) -> Result<Value, String> {
    let conn = open_db(path)?;
    let since = i64::try_from(day_start_ms(now_ms())).unwrap_or(0);
    let since_param: &dyn rusqlite::ToSql = &since;
    let counts = query_rows(
        &conn,
        "SELECT (SELECT COUNT(*) FROM pump) AS pumps, (SELECT COUNT(*) FROM terminal) AS terminals,
                (SELECT COUNT(*) FROM party WHERE kind = 'driver') AS drivers, (SELECT COUNT(*) FROM party WHERE kind = 'vehicle') AS vehicles,
                (SELECT COUNT(*) FROM credential) AS credentials, (SELECT COUNT(*) FROM sale) AS sales,
                (SELECT COALESCE(SUM(pumped_ml), 0) FROM sale) AS ml_total,
                (SELECT COUNT(*) FROM sale WHERE finished_at >= ?1) AS sales_today,
                (SELECT COALESCE(SUM(pumped_ml), 0) FROM sale WHERE finished_at >= ?1) AS ml_today,
                (SELECT COUNT(*) FROM fuel_session WHERE state IN ('paired','unlocking','ready','pumping')) AS active_sessions",
        &[since_param],
    )?;
    // Trạng thái của từng người trên TỪNG máy chấm công. Đơn vị đồng bộ là người (mỗi cặp máy và người một dòng `kind = 'party'`, gồm cả hồ sơ, thẻ, khuôn mặt),
    // nên `done` là 1 khi người đó đã lên máy và `total` luôn là 1; `rank`: failed/dead > pending > synced.
    let per_terminal = query_rows(
        &conn,
        "SELECT s.ref_id AS party_id, s.terminal_id,
                CASE WHEN s.state IN ('failed','dead') THEN 3 WHEN s.state = 'pending' THEN 2 ELSE 1 END AS rank,
                CASE WHEN s.state = 'synced' THEN 1 ELSE 0 END AS done, 1 AS total
         FROM terminal_sync s WHERE s.kind = 'party'
         ORDER BY s.terminal_id",
        &[],
    )?;
    let mut people = query_rows(
        &conn,
        "SELECT p.id, p.code, p.kind, p.name, p.plate, p.status, p.version, p.updated_at,
                (SELECT COUNT(*) FROM credential c WHERE c.party_id = p.id AND c.status = 'active') AS credentials,
                (SELECT GROUP_CONCAT(m, ',') FROM (SELECT DISTINCT c.method AS m FROM credential c WHERE c.party_id = p.id AND c.status = 'active' AND c.method <> 'fingerprint' ORDER BY c.method)) AS methods,
                (SELECT COUNT(*) FROM terminal_sync s WHERE s.kind = 'party' AND s.ref_id = p.id AND s.state = 'synced') AS on_terminals,
                (SELECT COUNT(*) FROM terminal_sync s WHERE s.kind = 'party' AND s.ref_id = p.id) AS terminals_total,
                (SELECT COUNT(*) FROM terminal_sync s WHERE s.kind = 'party' AND s.ref_id = p.id AND s.state IN ('failed','dead')) AS terminals_failed
         FROM party p ORDER BY p.kind, p.code",
        &[],
    )?;
    for person in &mut people {
        let id = person["id"].as_i64().unwrap_or(-1);
        let terminals: Vec<Value> = per_terminal
            .iter()
            .filter(|row| row["party_id"].as_i64() == Some(id))
            .map(|row| {
                let state = match row["rank"].as_i64().unwrap_or(1) {
                    3 => "failed",
                    2 => "pending",
                    _ => "synced",
                };
                json!({ "terminal_id": row["terminal_id"], "state": state, "done": row["done"], "total": row["total"] })
            })
            .collect();
        person["terminals"] = Value::Array(terminals);
    }
    Ok(json!({
        "counts": counts.first().cloned().unwrap_or(Value::Null),
        "cursor": query_rows(&conn, "SELECT cursor, updated_at FROM sync_cursor WHERE source = 'cloud'", &[])?.first().cloned().unwrap_or(Value::Null),
        "outbox": query_rows(&conn, "SELECT status, COUNT(*) AS n FROM outbox GROUP BY status", &[])?,
        "terminal_sync": query_rows(&conn, "SELECT terminal_id, state, COUNT(*) AS n FROM terminal_sync GROUP BY terminal_id, state", &[])?,
        "terminal_errors": query_rows(&conn, "SELECT terminal_id, kind, ref_id, attempts, last_error FROM terminal_sync WHERE state IN ('failed','dead') ORDER BY updated_at DESC LIMIT 50", &[])?,
        "unsynced_party": query_rows(&conn, "SELECT ref_id AS party_id, terminal_id, state FROM terminal_sync WHERE kind = 'party' AND state <> 'synced'", &[])?,
        "people": people,
        "sales": query_rows(
            &conn,
            "SELECT a.id, f.pump_id, f.pump_name, a.pumped_ml, a.finished_at, a.driver_name, a.vehicle_name, a.plate,
                    o.status AS outbox_status, o.attempts, o.last_error, o.sent_at
             FROM sale a JOIN fuel_session f ON f.id = a.session_id
             LEFT JOIN outbox o ON o.topic = 'sale.completed' AND o.idempotency_key = 'sale:' || f.pump_id || ':' || a.seq
             ORDER BY a.id DESC LIMIT 100",
            &[],
        )?,
    }))
}

/// Chi tiết đẩy xuống máy chấm công của MỘT người hoặc xe: từng máy, đã đẩy hay còn chờ, dấu vân tay đã đẩy, lỗi gì.
/// Mỗi máy một dòng (đơn vị đồng bộ là người: hồ sơ, thẻ, khuôn mặt đi chung trong một lần đẩy). `pushed_version`/`desired_version` là "thế hệ" của dòng
/// (tăng mỗi lần người hoặc thẻ, mặt của người đổi); `pushed_fingerprint` trống nghĩa là máy chưa nhận đủ hoặc cần đẩy lại.
pub fn person_sync(path: &str, party_id: i64) -> Result<Vec<Value>, String> {
    let conn = open_db(path)?;
    query_rows(
        &conn,
        "SELECT s.terminal_id, t.pump_id, s.kind, s.ref_id, s.state, s.desired_version, s.pushed_version, s.attempts, s.last_error, s.updated_at,
                s.pushed_fingerprint, 'Người (hồ sơ, thẻ, khuôn mặt)' AS what
         FROM terminal_sync s JOIN terminal t ON t.id = s.terminal_id
         WHERE s.kind = 'party' AND s.ref_id = ?1
         ORDER BY t.pump_id",
        &[&party_id],
    )
}

/// Đẩy lại xuống máy chấm công ngay (thủ công, kể cả dòng đã đẩy rồi): về `pending`, bỏ dấu vân tay đã đẩy (coi như máy chưa nhận gì nên dịch vụ đẩy ĐỦ chuỗi lệnh
/// của người đó, dù trạng thái mong muốn không đổi), đến hạn ngay. `party_id` rỗng là tất cả. Trả số dòng đã đổi.
pub fn terminal_sync_retry(path: &str, party_id: Option<i64>) -> Result<usize, String> {
    let conn = rusqlite::Connection::open(path).map_err(|e| format!("không mở được {path}: {e}"))?;
    conn.busy_timeout(std::time::Duration::from_secs(5)).map_err(|e| e.to_string())?;
    let now = i64::try_from(now_ms()).unwrap_or(0);
    conn.execute(
        "UPDATE terminal_sync SET state = 'pending', next_attempt_at = ?1, attempts = 0, pushed_version = 0, pushed_fingerprint = NULL, last_error = NULL
         WHERE kind = 'party' AND state IN ('pending','failed','dead','synced')
           AND (?2 IS NULL OR ref_id = ?2)",
        rusqlite::params![now, party_id],
    )
    .map_err(|e| e.to_string())
}

/// Xoá THỦ CÔNG một người hoặc xe khỏi các máy chấm công (hồ sơ, thẻ, khuôn mặt). Dữ liệu trên server và trong DB của trạm giữ nguyên.
/// Máy nào xoá xong thì bỏ các dòng đẩy tương ứng, để dịch vụ không tự đẩy lại cho tới khi người đó được sửa trên server.
pub fn remove_party_from_terminals(path: &str, party_id: i64) -> Result<Vec<StepOutcome>, String> {
    let (person, terminals) = {
        let conn = open_db(path)?;
        let party = query_rows(&conn, "SELECT id, kind, code, name, plate, status, valid_from, valid_to, version FROM party WHERE id = ?1", &[&party_id])?
            .into_iter()
            .next()
            .ok_or_else(|| format!("không có người hoặc xe {party_id}"))?;
        let credentials = query_rows(&conn, "SELECT id, method, external_id, status, version FROM credential WHERE party_id = ?1", &[&party_id])?;
        // Chỉ các máy đã (hoặc đang chờ) nhận người này; chưa có dòng nào thì thử mọi máy.
        let mut rows = query_rows(
            &conn,
            "SELECT DISTINCT t.id, t.host, t.port, t.https, t.username, t.password, t.version FROM terminal t
             JOIN terminal_sync s ON s.terminal_id = t.id
             WHERE s.kind = 'party' AND s.ref_id = ?1",
            &[&party_id],
        )?;
        if rows.is_empty() {
            rows = query_rows(&conn, "SELECT id, host, port, https, username, password, version FROM terminal", &[])?;
        }
        let person: PersonEntry = serde_json::from_value(json!({
            "id": party["id"], "kind": party["kind"], "code": party["code"], "name": party["name"], "plate": party["plate"],
            "status": party["status"], "valid_from": party["valid_from"], "valid_to": party["valid_to"], "version": party["version"],
            "credentials": credentials.iter().map(|c| json!({
                "id": c["id"], "method": c["method"], "external_id": c["external_id"], "status": c["status"], "version": c["version"],
            })).collect::<Vec<_>>(),
        }))
        .map_err(|e| format!("dữ liệu người không đọc được: {e}"))?;
        let terminals: Vec<TerminalEntry> = rows
            .iter()
            .map(|t| TerminalEntry {
                id: t["id"].as_str().unwrap_or("").to_string(),
                host: t["host"].as_str().unwrap_or("").to_string(),
                port: u32::try_from(t["port"].as_i64().unwrap_or(80)).unwrap_or(80),
                https: t["https"].as_i64() == Some(1),
                username: t["username"].as_str().unwrap_or("").to_string(),
                password: t["password"].as_str().unwrap_or("").to_string(),
                version: u64::try_from(t["version"].as_i64().unwrap_or(0)).unwrap_or(0),
            })
            .collect();
        (person, terminals)
    };

    let outcomes = run_person_steps(&person, &terminals, true);

    // Máy nào mọi bước đều xong thì bỏ các dòng đẩy của người này trên máy đó.
    let conn = rusqlite::Connection::open(path).map_err(|e| format!("không mở được {path}: {e}"))?;
    conn.busy_timeout(std::time::Duration::from_secs(5)).map_err(|e| e.to_string())?;
    for terminal in &terminals {
        if outcomes.iter().filter(|o| o.terminal == terminal.id).all(|o| o.ok) {
            conn.execute(
                "DELETE FROM terminal_sync WHERE terminal_id = ?1
                   AND kind = 'party' AND ref_id = ?2",
                rusqlite::params![terminal.id, party_id],
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(outcomes)
}

// ---------- danh sách người đang nằm trên máy chấm công ----------

/// Máy chấm công của trạm theo `terminal_id` (đọc từ DB của dịch vụ, có cả mật khẩu để đăng nhập máy).
fn load_terminal(path: &str, terminal_id: &str) -> Result<TerminalEntry, String> {
    let conn = open_db(path)?;
    let rows = query_rows(&conn, "SELECT id, host, port, https, username, password, version FROM terminal WHERE id = ?1", &[&terminal_id])?;
    let t = rows.first().ok_or_else(|| format!("không có máy chấm công {terminal_id}"))?;
    Ok(TerminalEntry {
        id: t["id"].as_str().unwrap_or("").to_string(),
        host: t["host"].as_str().unwrap_or("").to_string(),
        port: u32::try_from(t["port"].as_i64().unwrap_or(80)).unwrap_or(80),
        https: t["https"].as_i64() == Some(1),
        username: t["username"].as_str().unwrap_or("").to_string(),
        password: t["password"].as_str().unwrap_or("").to_string(),
        version: u64::try_from(t["version"].as_i64().unwrap_or(0)).unwrap_or(0),
    })
}

/// Tìm kiếm có phân trang của ISAPI (`UserInfo/Search`, `CardInfo/Search`): trả mọi dòng của máy.
fn isapi_search(http: &UreqHttp, path: &str, cond_key: &str, result_key: &str, list_key: &str) -> Result<Vec<Value>, String> {
    const PAGE: usize = 30;
    const MAX_ROWS: usize = 5_000;
    let mut all: Vec<Value> = Vec::new();
    loop {
        let body = json!({ cond_key: { "searchID": "dev-console", "searchResultPosition": all.len(), "maxResults": PAGE } });
        let request = HttpRequest {
            method: HttpMethod::Post,
            path: path.to_string(),
            body: Body::Bytes { content_type: "application/json".to_string(), data: body.to_string().into_bytes() },
            timeout: DurationMs(15_000),
        };
        let response = http.send(&request).map_err(|e| e.to_string())?;
        match response.status {
            200..=299 => {}
            401 => return Err("sai tên đăng nhập hoặc mật khẩu máy chấm công (HTTP 401)".to_string()),
            status => return Err(format!("máy trả HTTP {status}: {}", String::from_utf8_lossy(&response.body).chars().take(200).collect::<String>())),
        }
        let parsed: Value = serde_json::from_slice(&response.body).map_err(|e| format!("máy trả dữ liệu không đọc được: {e}"))?;
        let node = &parsed[result_key];
        let page_rows = node[list_key].as_array().cloned().unwrap_or_default();
        let got = page_rows.len();
        all.extend(page_rows);
        if got == 0 || node["responseStatusStrg"] != "MORE" || all.len() >= MAX_ROWS {
            break;
        }
    }
    Ok(all)
}

fn same_text(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// ĐỌC danh sách người, xe đang có trên một máy chấm công (chỉ đọc) và so với danh mục của trạm.
/// Mỗi dòng có `status`: `khop`, `thieu_tren_may` (danh mục có mà máy chưa có), `thua_tren_may` (máy có mà danh mục không có),
/// `lech` (có ở cả hai nhưng tên, thẻ hoặc khuôn mặt khác nhau; `diffs` nói khác ở đâu).
pub fn terminal_directory(path: &str, terminal_id: &str) -> Result<Value, String> {
    let terminal = load_terminal(path, terminal_id)?;
    let http = UreqHttp::new(logic::endpoint(&terminal)?);
    let users = isapi_search(&http, "/ISAPI/AccessControl/UserInfo/Search?format=json", "UserInfoSearchCond", "UserInfoSearch", "UserInfo")?;
    let cards = isapi_search(&http, "/ISAPI/AccessControl/CardInfo/Search?format=json", "CardInfoSearchCond", "CardInfoSearch", "CardInfo")?;

    // Danh mục của trạm: người, thẻ còn hiệu lực, khuôn mặt còn hiệu lực.
    let conn = open_db(path)?;
    let parties = query_rows(
        &conn,
        "SELECT p.id, p.code, p.kind, p.name, p.plate, p.status,
                (SELECT COUNT(*) FROM credential c WHERE c.party_id = p.id AND c.method = 'face' AND c.status = 'active') AS faces
         FROM party p",
        &[],
    )?;
    let local_cards = query_rows(&conn, "SELECT p.code, c.external_id FROM credential c JOIN party p ON p.id = c.party_id WHERE c.method = 'card' AND c.status = 'active'", &[])?;
    let expected: std::collections::HashSet<String> = query_rows(
        &conn,
        "SELECT DISTINCT p.code FROM terminal_sync s JOIN party p ON p.id = s.ref_id WHERE s.kind = 'party' AND s.terminal_id = ?1 AND p.status = 'active'",
        &[&terminal_id],
    )?
    .iter()
    .filter_map(|r| r["code"].as_str().map(str::to_string))
    .collect();

    let cards_on_device = |code: &str| -> Vec<String> {
        let mut list: Vec<String> = cards.iter().filter(|c| c["employeeNo"] == code).filter_map(|c| c["cardNo"].as_str().map(str::to_string)).collect();
        list.sort();
        list
    };
    let cards_in_catalog = |code: &str| -> Vec<String> {
        let mut list: Vec<String> = local_cards.iter().filter(|c| c["code"] == code).filter_map(|c| c["external_id"].as_str().map(str::to_string)).collect();
        list.sort();
        list
    };

    let mut rows: Vec<Value> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for user in &users {
        let code = user["employeeNo"].as_str().unwrap_or("").to_string();
        let name = user["name"].as_str().unwrap_or("").to_string();
        let faces = user["numOfFace"].as_i64().unwrap_or(0);
        let device_cards = cards_on_device(&code);
        seen.insert(code.clone());
        let local = parties.iter().find(|p| p["code"] == code.as_str());
        let (status, diffs, local_name, kind) = match local {
            None => ("thua_tren_may", Vec::<String>::new(), Value::Null, Value::Null),
            // Người đã bị ngưng, cấm hoặc xóa: không được nằm trên máy nữa.
            Some(p) if p["status"] != "active" => ("thua_tren_may", vec![format!("trạng thái trong danh mục: {}", p["status"].as_str().unwrap_or("?"))], p["name"].clone(), p["kind"].clone()),
            Some(p) => {
                let mut diffs = Vec::new();
                let local_name = p["name"].as_str().unwrap_or("");
                let plate = p["plate"].as_str().unwrap_or("");
                if !same_text(&name, local_name) && !(p["kind"] == "vehicle" && same_text(&name, plate)) {
                    diffs.push(format!("tên: máy '{name}', danh mục '{local_name}'"));
                }
                let catalog_cards = cards_in_catalog(&code);
                if device_cards != catalog_cards {
                    diffs.push(format!("thẻ: máy [{}], danh mục [{}]", device_cards.join(", "), catalog_cards.join(", ")));
                }
                let catalog_faces = p["faces"].as_i64().unwrap_or(0);
                if (faces > 0) != (catalog_faces > 0) {
                    diffs.push(format!("khuôn mặt: máy {faces}, danh mục {catalog_faces}"));
                }
                (if diffs.is_empty() { "khop" } else { "lech" }, diffs, p["name"].clone(), p["kind"].clone())
            }
        };
        rows.push(json!({ "code": code, "device_name": name, "catalog_name": local_name, "kind": kind, "device_cards": device_cards, "faces": faces, "status": status, "diffs": diffs }));
    }
    for p in &parties {
        let code = p["code"].as_str().unwrap_or("").to_string();
        if expected.contains(&code) && !seen.contains(&code) {
            rows.push(json!({
                "code": code, "device_name": null, "catalog_name": p["name"], "kind": p["kind"], "device_cards": [], "faces": 0,
                "status": "thieu_tren_may", "diffs": [],
            }));
        }
    }
    Ok(json!({ "terminal": terminal.id, "host": terminal.host, "users": users.len(), "cards": cards.len(), "rows": rows }))
}

/// Xoá một người đang nằm trên máy chấm công mà danh mục không có (hồ sơ, thẻ, khuôn mặt). Chỉ động tới MỘT máy.
pub fn terminal_remove_user(path: &str, terminal_id: &str, employee_no: &str) -> Result<Vec<StepOutcome>, String> {
    let terminal = load_terminal(path, terminal_id)?;
    let http = UreqHttp::new(logic::endpoint(&terminal)?);
    let cards = isapi_search(&http, "/ISAPI/AccessControl/CardInfo/Search?format=json", "CardInfoSearchCond", "CardInfoSearch", "CardInfo")?;
    let users = isapi_search(&http, "/ISAPI/AccessControl/UserInfo/Search?format=json", "UserInfoSearchCond", "UserInfoSearch", "UserInfo")?;
    let user = users.iter().find(|u| u["employeeNo"] == employee_no).ok_or_else(|| format!("máy không có người {employee_no}"))?;
    let mut credentials: Vec<Value> = cards
        .iter()
        .filter(|c| c["employeeNo"] == employee_no)
        .filter_map(|c| c["cardNo"].as_str())
        .enumerate()
        .map(|(i, card)| json!({ "id": i + 1, "method": "card", "external_id": card, "status": "active", "version": 1 }))
        .collect();
    if user["numOfFace"].as_i64().unwrap_or(0) > 0 {
        credentials.push(json!({ "id": 9_999, "method": "face", "external_id": employee_no, "status": "active", "version": 1 }));
    }
    let person: PersonEntry = serde_json::from_value(json!({
        "id": 1, "kind": "driver", "code": employee_no, "name": user["name"], "status": "active", "version": 1, "credentials": credentials,
    }))
    .map_err(|e| format!("không dựng được người cần xoá: {e}"))?;
    Ok(run_person_steps(&person, std::slice::from_ref(&terminal), true))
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
                a.pumped_ml, a.seq AS sale_seq,
                COALESCE(os.status, oc.status) AS sync_status, COALESCE(os.sent_at, oc.sent_at) AS synced_at,
                COALESCE(os.last_error, oc.last_error) AS sync_error
         FROM fuel_session f
         LEFT JOIN party d ON d.id = f.driver_id LEFT JOIN party v ON v.id = f.vehicle_id
         LEFT JOIN sale a ON a.session_id = f.id
         LEFT JOIN outbox os ON os.topic = 'sale.completed' AND os.idempotency_key = 'sale:' || f.pump_id || ':' || a.seq
         LEFT JOIN outbox oc ON oc.topic = 'session.closed' AND oc.idempotency_key = 'session:' || f.id || ':closed'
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

/// Các đường dẫn tìm thấy tự động.
#[derive(Serialize, Default)]
pub struct Discovered {
    /// Tệp catalog (chỉ có khi chạy trong thư mục dự án).
    pub catalog: Option<String>,
    /// Tệp edge.conf.
    pub edge_conf: Option<String>,
    /// DB của edge-service (`edge.db` trong `data_dir` của edge.conf).
    pub db: Option<String>,
    /// Tìm thấy edge.conf nhờ đâu: `tham số --conf`, `biến EDGE_CONF`, `mặc định của máy` hoặc `thư mục dev`.
    pub source: Option<String>,
    /// Tệp mặc định của máy này (để báo người dùng biết nên đặt tệp ở đâu khi không tìm thấy).
    pub default_conf: String,
}

/// Tệp edge.conf mặc định của máy khi chạy thật: Windows `%ProgramData%\FuelStation\edge.conf`,
/// Linux `/etc/fuel-station/edge.conf`. Giữ khớp với `edge_service::config::default_conf_path` và thư mục `deploy/`.
#[must_use]
pub fn default_conf_path() -> std::path::PathBuf {
    if cfg!(windows) {
        let base = std::env::var("ProgramData").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| r"C:\ProgramData".to_string());
        std::path::Path::new(&base).join("FuelStation").join("edge.conf")
    } else {
        std::path::PathBuf::from("/etc/fuel-station/edge.conf")
    }
}

/// Giá trị sau `--conf` (hoặc `--conf=...`) trong tham số dòng lệnh.
fn conf_from_args(args: &[String]) -> Option<String> {
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--conf" {
            return iter.next().cloned();
        }
        if let Some(value) = arg.strip_prefix("--conf=") {
            return Some(value.to_string());
        }
    }
    None
}

/// DB nằm ở `data_dir` của edge.conf (không có `data_dir` thì `fallback`), tên `edge.db`.
fn db_of(edge_conf: &str, fallback: Option<std::path::PathBuf>) -> Option<String> {
    let data_dir = read_edge_conf(edge_conf)
        .ok()
        .and_then(|rows| rows.iter().find(|r| r["key"] == "data_dir").and_then(|r| r["value"].as_str().map(str::to_string)))
        .filter(|d| !d.is_empty())
        .map(std::path::PathBuf::from)
        .or(fallback)?;
    let db = data_dir.join("edge.db");
    db.exists().then(|| db.to_string_lossy().into_owned())
}

/// Tìm edge.conf (rồi suy ra DB) theo thứ tự: `--conf <đường dẫn>`, biến môi trường `EDGE_CONF`, tệp mặc định của máy,
/// cuối cùng là thư mục `dev/` của dự án (đi ngược từ tệp chạy và thư mục hiện tại; chỉ có trên máy dev).
/// Chỉ cần biết edge.conf: DB, `edge.pid`, `stop.flag`, `sync.flag` đều nằm trong `data_dir` của nó.
pub fn discover() -> Discovered {
    let args: Vec<String> = std::env::args().collect();
    discover_with(conf_from_args(&args), std::env::var("EDGE_CONF").ok())
}

fn discover_with(arg: Option<String>, env_conf: Option<String>) -> Discovered {
    let default_conf = default_conf_path();
    let mut found = Discovered { default_conf: default_conf.to_string_lossy().into_owned(), ..Discovered::default() };

    let candidates = [
        (arg, "tham số --conf"),
        (env_conf, "biến EDGE_CONF"),
        (default_conf.exists().then(|| default_conf.to_string_lossy().into_owned()), "mặc định của máy"),
    ];
    for (path, source) in candidates {
        if let Some(path) = path.filter(|p| !p.is_empty() && std::path::Path::new(p).exists()) {
            found.db = db_of(&path, None);
            found.edge_conf = Some(path);
            found.source = Some(source.to_string());
            return found;
        }
    }

    // Máy dev: thư mục `dev/` của dự án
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
            found.db = edge_conf.as_deref().and_then(|p| db_of(p, Some(dev.join("data"))));
            found.catalog = file("catalog.json");
            found.source = edge_conf.is_some().then(|| "thư mục dev".to_string());
            found.edge_conf = edge_conf;
            return found;
        }
    }
    found
}

#[cfg(test)]
mod discover_tests {
    use super::*;

    #[test]
    fn conf_arg_forms() {
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        assert_eq!(conf_from_args(&args(&["app", "--conf", "a.conf"])), Some("a.conf".to_string()));
        assert_eq!(conf_from_args(&args(&["app", "--conf=b.conf"])), Some("b.conf".to_string()));
        assert_eq!(conf_from_args(&args(&["app"])), None);
    }

    /// edge.conf cho biết data_dir, DB là edge.db trong đó; không cần chọn DB riêng.
    #[test]
    fn db_is_derived_from_data_dir_of_the_conf() {
        let dir = std::env::temp_dir().join(format!("dc-discover-{}", std::process::id()));
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("edge.db"), b"").unwrap();
        let conf = dir.join("edge.conf");
        std::fs::write(&conf, format!("server_url = http://x\ntoken = t\ndata_dir = {}\n", data.display())).unwrap();

        let found = discover_with(Some(conf.to_string_lossy().into_owned()), None);
        assert_eq!(found.edge_conf.as_deref(), conf.to_str());
        assert_eq!(found.db.as_deref(), data.join("edge.db").to_str());
        assert_eq!(found.source.as_deref(), Some("tham số --conf"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod sync_tests {
    use super::*;

    /// DB tạm có đủ schema của dịch vụ (đúng các migration của adapter-sqlite) và dữ liệu mẫu: 1 trụ, 2 máy, 2 người.
    fn temp_db(name: &str) -> (std::path::PathBuf, String) {
        let dir = std::env::temp_dir().join(format!("dc-sync-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("edge.db");
        let conn = rusqlite::Connection::open(&path).unwrap();
        for sql in [
            include_str!("../../../../crates/adapters/adapter-sqlite/migrations/0001_init.sql"),
            include_str!("../../../../crates/adapters/adapter-sqlite/migrations/0002_face_image.sql"),
            include_str!("../../../../crates/adapters/adapter-sqlite/migrations/0003_party_allowed_here.sql"),
            include_str!("../../../../crates/adapters/adapter-sqlite/migrations/0004_sensor_identity.sql"),
            include_str!("../../../../crates/adapters/adapter-sqlite/migrations/0005_drop_party_allowed_here.sql"),
            include_str!("../../../../crates/adapters/adapter-sqlite/migrations/0006_sync_by_person.sql"),
        ] {
            conn.execute_batch(sql).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO pump(id, name, updated_at) VALUES (1, 'Trụ 1', 0), (2, 'Trụ 2', 0);
             INSERT INTO terminal(id, pump_id, host, port, https, username, password, updated_at) VALUES
               ('T1', 1, '192.168.1.1', 80, 0, 'a', 'b', 0), ('T2', 2, '192.168.1.2', 80, 0, 'a', 'b', 0);
             INSERT INTO party(id, code, kind, name, status, created_at, updated_at, version) VALUES
               (1, 'p1', 'driver', 'Một', 'active', 0, 0, 1), (2, 'p2', 'driver', 'Hai', 'active', 0, 0, 1);
             INSERT INTO terminal_sync(terminal_id, kind, ref_id, desired_version, pushed_version, state, next_attempt_at, updated_at, pushed_fingerprint) VALUES
               ('T1', 'party', 1, 2, 2, 'synced', 0, 0, 'aaaa'), ('T1', 'party', 2, 1, 1, 'synced', 0, 0, 'bbbb'),
               ('T2', 'party', 1, 2, 2, 'synced', 0, 0, 'aaaa'), ('T2', 'party', 2, 1, 0, 'pending', 0, 0, NULL);",
        )
        .unwrap();
        (dir, path.to_string_lossy().into_owned())
    }

    /// "Đẩy tất cả": mọi dòng người về pending, dấu vân tay đã đẩy trống (dịch vụ đẩy lại ĐỦ chuỗi lệnh dù trạng thái mong muốn không đổi)
    #[test]
    fn push_all_requeues_every_person_and_forgets_the_pushed_fingerprint() {
        let (dir, db) = temp_db("all");

        let changed = terminal_sync_retry(&db, None).unwrap();

        let conn = open_db(&db).unwrap();
        let rows = query_rows(&conn, "SELECT state, pushed_fingerprint, pushed_version FROM terminal_sync", &[]).unwrap();
        assert_eq!(changed, 4);
        assert!(rows.iter().all(|r| r["state"] == "pending" && r["pushed_fingerprint"].is_null() && r["pushed_version"] == 0), "{rows:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// đẩy lại cho một người: chỉ dòng của người đó (trên mọi máy)
    #[test]
    fn push_one_person_requeues_only_that_person() {
        let (dir, db) = temp_db("one");

        let changed = terminal_sync_retry(&db, Some(1)).unwrap();

        let conn = open_db(&db).unwrap();
        let rows = query_rows(&conn, "SELECT ref_id, state FROM terminal_sync WHERE state = 'synced'", &[]).unwrap();
        assert_eq!(changed, 2, "người 1 trên hai máy");
        assert_eq!(rows.len(), 1, "người 2 trên T1 vẫn synced: {rows:?}");
        assert_eq!(rows[0]["ref_id"], 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// chi tiết của một người: mỗi máy đúng một dòng (hồ sơ, thẻ, mặt đi chung), kèm dấu vân tay đã đẩy
    #[test]
    fn person_sync_has_one_row_per_terminal_with_the_pushed_fingerprint() {
        let (dir, db) = temp_db("detail");

        let rows = person_sync(&db, 2).unwrap();

        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["terminal_id"], "T1");
        assert_eq!(rows[0]["pushed_fingerprint"], "bbbb");
        assert!(rows[1]["pushed_fingerprint"].is_null(), "T2 chưa nhận người 2");
        assert!(rows.iter().all(|r| r["kind"] == "party"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// bảng người: mỗi người một ô cho mỗi máy; synced / pending đúng với dòng đồng bộ
    #[test]
    fn people_table_shows_one_cell_per_terminal() {
        let (dir, db) = temp_db("people");

        let overview = sync_local(&db).unwrap();

        let people = overview["people"].as_array().unwrap();
        let cells = |code: &str| -> Vec<(String, String)> {
            people
                .iter()
                .find(|p| p["code"] == code)
                .unwrap()["terminals"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| (t["terminal_id"].as_str().unwrap().to_string(), t["state"].as_str().unwrap().to_string()))
                .collect()
        };
        assert_eq!(cells("p1"), vec![("T1".to_string(), "synced".to_string()), ("T2".to_string(), "synced".to_string())]);
        assert_eq!(cells("p2"), vec![("T1".to_string(), "synced".to_string()), ("T2".to_string(), "pending".to_string())]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
