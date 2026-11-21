//! Máy chủ MCP (stdio, JSON-RPC theo dòng) cho công cụ dev: để Claude hoặc client MCP khác sửa catalog, đẩy người xuống máy chấm công,
//! thử thiết bị và xem dashboard, phiên đổ trên DB của `edge-service`. Dùng chung `ops` với giao diện Tauri.
//!
//! Chạy: `cargo run --bin dev_mcp` (hoặc đăng ký tệp exe vào `.mcp.json`, xem `README.md`).

use std::io::{BufRead, Write};

use adapter_cloud_http::{Catalog, PersonEntry, PersonStatus};
use dev_console::{logic, ops};
use serde_json::{Value, json};

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({ "name": name, "description": description,
            "inputSchema": { "type": "object", "properties": properties, "required": required } })
}

fn tools() -> Vec<Value> {
    let s = |d: &str| json!({ "type": "string", "description": d });
    let n = |d: &str| json!({ "type": "integer", "description": d });
    let catalog = s("Đường dẫn tệp catalog JSON");
    let db = s("Đường dẫn DB SQLite của edge-service");
    vec![
        tool("catalog_get", "Đọc toàn bộ catalog (trụ, bộ số, máy chấm công, người, xe, thẻ, mặt).", json!({ "catalog": catalog }), &["catalog"]),
        tool("catalog_set", "Ghi đè toàn bộ catalog (JSON đầy đủ). Tự tăng version phần đổi và revision.", json!({ "catalog": catalog, "content": { "type": "object", "description": "Nội dung catalog" } }), &["catalog", "content"]),
        tool("person_upsert", "Thêm hoặc sửa MỘT người hoặc xe (theo `code`) trong catalog; tự tăng version. `person` theo định dạng PersonEntry (id, version, status có thể bỏ).", json!({ "catalog": catalog, "person": { "type": "object" } }), &["catalog", "person"]),
        tool("person_remove_from_catalog", "Xóa một người hoặc xe khỏi catalog theo mã.", json!({ "catalog": catalog, "code": s("Mã người hoặc xe") }), &["catalog", "code"]),
        tool("card_number", "Đổi UID dạng 79:7F:3B:E6 sang số thẻ (format: hex, dec_be, dec_le).", json!({ "uid": s("UID hex"), "format": s("hex | dec_be | dec_le") }), &["uid", "format"]),
        tool("terminal_test", "Thử kết nối máy chấm công của một trụ (đọc deviceInfo).", json!({ "catalog": catalog, "pump_id": n("Mã trụ") }), &["catalog", "pump_id"]),
        tool("terminal_beep", "Phát tiếng bíp ra loa máy chấm công của một trụ.", json!({ "catalog": catalog, "pump_id": n("Mã trụ") }), &["catalog", "pump_id"]),
        tool("person_push", "Đẩy một người xuống máy chấm công (mọi máy có cấu hình, hoặc chỉ trụ `pump_id`). Người bị cấm hoặc ngừng thì gỡ khỏi máy.", json!({ "catalog": catalog, "code": s("Mã người"), "pump_id": n("Chỉ trụ này (tùy chọn)") }), &["catalog", "code"]),
        tool("person_remove_from_terminals", "Gỡ một người khỏi máy chấm công (mặt, thẻ, người).", json!({ "catalog": catalog, "code": s("Mã người"), "pump_id": n("Chỉ trụ này (tùy chọn)") }), &["catalog", "code"]),
        tool("pump_read_status", "Đọc trạng thái bộ số Montech qua RS-485 (chỉ đọc).", json!({ "catalog": catalog, "pump_id": n("Mã trụ") }), &["catalog", "pump_id"]),
        tool("serial_ports", "Liệt kê cổng COM trên máy.", json!({}), &[]),
        tool("edge_conf_get", "Đọc edge.conf theo các khóa chuẩn.", json!({ "path": s("Đường dẫn edge.conf") }), &["path"]),
        tool("edge_conf_set", "Ghi edge.conf từ các cặp khóa-giá trị (khóa rỗng bị bỏ).", json!({ "path": s("Đường dẫn edge.conf"), "values": { "type": "object", "description": "khóa -> giá trị" } }), &["path", "values"]),
        tool("service_status", "Trạng thái edge-service THẬT: đang chạy không, PID, ai bật, chế độ server (http hay mock).", json!({ "conf": { "type": "string", "description": "đường dẫn edge.conf" } }), &["conf"]),
        tool("service_start", "Bật edge-service thật với edge.conf này (tự build nếu chưa có tệp chạy). Nhật ký ghi vào <data_dir>/service.log.", json!({ "conf": { "type": "string" } }), &["conf"]),
        tool("service_stop", "Dừng êm edge-service (khóa van các trụ trước khi thoát); quá hạn mới ép tắt.", json!({ "conf": { "type": "string" } }), &["conf"]),
        tool("service_log", "Các dòng cuối nhật ký của edge-service.", json!({ "conf": { "type": "string" }, "lines": { "type": "integer" } }), &["conf"]),
        tool("service_pumps", "Các trụ edge-service đang xử lý: bộ số (COM, serial), máy chấm công (IP), phiên gần nhất, lượt hôm nay, và tình trạng chạy suy từ nhật ký.", json!({ "conf": { "type": "string" }, "db": db }), &["conf", "db"]),
        tool("server_config", "Cấu hình đầy đủ của trạm đang có trên server (kéo trực tiếp): trụ kèm bộ số và máy chấm công, tài xế, xe, thẻ. Mật khẩu máy chấm công bị che trừ khi show_password.", json!({ "conf": { "type": "string" }, "show_password": { "type": "boolean" } }), &["conf"]),
        tool("cloud_check", "Kiểm tra kết nối từ edge.conf tới server thật: tới được không, khóa API hợp lệ không, còn bao nhiêu thay đổi danh mục chưa kéo.", json!({ "conf": { "type": "string" }, "db": { "type": "string" } }), &["conf"]),
        tool("outbox_overview", "Đồng bộ với server: cursor, outbox theo trạng thái, các dòng gần nhất kèm lỗi.", json!({ "db": db }), &["db"]),
        tool("outbox_retry", "Gửi lại outbox ngay (dòng dead về pending, dòng chờ đến hạn ngay). Bỏ `id` là tất cả.", json!({ "db": db, "id": { "type": "integer" } }), &["db"]),
        tool("dashboard", "Dashboard từ DB: từng trụ (phiên mới nhất, hôm nay), phiên đang chạy, đồng bộ máy, outbox, quẹt bị từ chối.", json!({ "db": db }), &["db"]),
        tool("sessions", "Danh sách phiên đổ (mới nhất trước), lọc theo trụ và trạng thái.", json!({ "db": db, "pump_id": n("Mã trụ"), "state": s("Trạng thái"), "limit": n("Tối đa (mặc định 50)") }), &["db"]),
        tool("session_detail", "Chi tiết một phiên đổ: người, thẻ, lịch sử trạng thái, giao dịch, nhật ký xác thực.", json!({ "db": db, "session_id": n("Mã phiên") }), &["db", "session_id"]),
        tool("db_overview", "Tổng quan DB: số lượng, terminal_sync, lỗi đồng bộ, nhật ký xác thực.", json!({ "db": db }), &["db"]),
    ]
}

fn str_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key).and_then(Value::as_str).ok_or_else(|| format!("thiếu tham số `{key}`"))
}

fn int_arg(args: &Value, key: &str) -> Option<i64> {
    args.get(key).and_then(Value::as_i64)
}

fn pump_of(catalog: &Catalog, args: &Value) -> Result<adapter_cloud_http::PumpEntry, String> {
    let id = int_arg(args, "pump_id").ok_or("thiếu tham số `pump_id`")?;
    catalog.pumps.iter().find(|p| p.id == id).cloned().ok_or_else(|| format!("catalog không có trụ {id}"))
}

fn terminals_of(catalog: &Catalog, args: &Value) -> Result<Vec<adapter_cloud_http::TerminalEntry>, String> {
    let wanted = int_arg(args, "pump_id");
    let list: Vec<_> = catalog.pumps.iter().filter(|p| wanted.is_none_or(|w| w == p.id)).filter_map(|p| p.terminal.clone()).collect();
    if list.is_empty() { Err("không có máy chấm công nào khớp trong catalog".to_string()) } else { Ok(list) }
}

fn person_of(catalog: &Catalog, code: &str) -> Result<PersonEntry, String> {
    catalog.people.iter().find(|p| p.code == code).cloned().ok_or_else(|| format!("catalog không có người hoặc xe mã {code}"))
}

fn to_value<T: serde::Serialize>(value: T) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|e| e.to_string())
}

/// Điền các trường người dùng thường bỏ (id, version, status, id và version của credential, mã nhân viên cho mặt và vân tay).
fn fill_person_defaults(raw: &mut Value, catalog: &Catalog, code: &str, existing_id: Option<i64>) {
    let default_id = existing_id.unwrap_or_else(|| catalog.people.iter().map(|p| p.id).max().unwrap_or(1000) + 1);
    let Some(object) = raw.as_object_mut() else { return };
    object.entry("id").or_insert(json!(default_id));
    object.entry("version").or_insert(json!(1));
    object.entry("status").or_insert(json!("active"));
    let mut next = catalog.people.iter().flat_map(|p| p.credentials.iter().map(|c| c.id)).max().unwrap_or(0);
    if let Some(credentials) = object.get_mut("credentials").and_then(Value::as_array_mut) {
        for credential in credentials {
            let Some(c) = credential.as_object_mut() else { continue };
            if !c.contains_key("id") {
                next += 1;
                c.insert("id".into(), json!(next));
            }
            c.entry("version").or_insert(json!(1));
            c.entry("status").or_insert(json!("active"));
            if c.get("method").and_then(Value::as_str) != Some("card") {
                c.entry("external_id").or_insert(json!(code));
            }
        }
    }
}

fn call(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "catalog_get" => to_value(ops::load_catalog(str_arg(args, "catalog")?)?),
        "catalog_set" => {
            let path = str_arg(args, "catalog")?;
            let mut new: Catalog = serde_json::from_value(args.get("content").cloned().unwrap_or(Value::Null)).map_err(|e| format!("content sai: {e}"))?;
            logic::bump_versions(&ops::load_catalog(path)?, &mut new);
            Ok(json!({ "revision": ops::save_catalog(path, new)? }))
        }
        "person_upsert" => {
            let path = str_arg(args, "catalog")?;
            let original = ops::load_catalog(path)?;
            let mut catalog = original.clone();
            let mut raw = args.get("person").cloned().ok_or("thiếu `person`")?;
            let code = raw.get("code").and_then(Value::as_str).ok_or("person thiếu `code`")?.to_string();
            let existing = catalog.people.iter().position(|p| p.code == code);
            fill_person_defaults(&mut raw, &catalog, &code, existing.map(|i| catalog.people[i].id));
            let person: PersonEntry = serde_json::from_value(raw).map_err(|e| format!("person sai: {e}"))?;
            match existing {
                Some(i) => catalog.people[i] = person,
                None => catalog.people.push(person),
            }
            logic::bump_versions(&original, &mut catalog);
            Ok(json!({ "revision": ops::save_catalog(path, catalog)?, "code": code }))
        }
        "person_remove_from_catalog" => {
            let path = str_arg(args, "catalog")?;
            let mut catalog = ops::load_catalog(path)?;
            let code = str_arg(args, "code")?;
            let before = catalog.people.len();
            catalog.people.retain(|p| p.code != code);
            if catalog.people.len() == before {
                return Err(format!("catalog không có {code}"));
            }
            Ok(json!({ "revision": ops::save_catalog(path, catalog)? }))
        }
        "card_number" => Ok(json!(logic::card_number(str_arg(args, "uid")?, logic::CardFormat::parse(str_arg(args, "format")?)?)?)),
        "terminal_test" => {
            let pump = pump_of(&ops::load_catalog(str_arg(args, "catalog")?)?, args)?;
            to_value(ops::test_terminal(&pump.terminal.ok_or("trụ chưa có máy chấm công")?)?)
        }
        "terminal_beep" => {
            let pump = pump_of(&ops::load_catalog(str_arg(args, "catalog")?)?, args)?;
            ops::beep_terminal(&pump.terminal.ok_or("trụ chưa có máy chấm công")?)?;
            Ok(json!("đã phát"))
        }
        "person_push" | "person_remove_from_terminals" => {
            let catalog = ops::load_catalog(str_arg(args, "catalog")?)?;
            let person = person_of(&catalog, str_arg(args, "code")?)?;
            if name == "person_push" && person.status == PersonStatus::Active && person.name.is_empty() {
                return Err("người chưa có tên".into());
            }
            to_value(ops::run_person_steps(&person, &terminals_of(&catalog, args)?, name == "person_remove_from_terminals"))
        }
        "pump_read_status" => {
            let pump = pump_of(&ops::load_catalog(str_arg(args, "catalog")?)?, args)?;
            to_value(ops::read_pump_status(&pump.sensor.ok_or("trụ chưa có bộ số")?)?)
        }
        "serial_ports" => to_value(ops::list_serial_ports()),
        "edge_conf_get" => to_value(ops::read_edge_conf(str_arg(args, "path")?)?),
        "edge_conf_set" => {
            let pairs: Vec<(String, String)> = args
                .get("values")
                .and_then(Value::as_object)
                .ok_or("thiếu `values`")?
                .iter()
                .map(|(k, v)| (k.clone(), v.as_str().map_or_else(|| v.to_string(), str::to_string)))
                .collect();
            ops::write_edge_conf(str_arg(args, "path")?, &pairs)?;
            Ok(json!("đã ghi"))
        }
        "service_status" => Ok(dev_console::service::status(str_arg(args, "conf")?)),
        "service_start" => dev_console::service::start(str_arg(args, "conf")?),
        "service_stop" => dev_console::service::stop(str_arg(args, "conf")?),
        "service_log" => to_value(dev_console::service::log_tail(
            str_arg(args, "conf")?,
            usize::try_from(int_arg(args, "lines").unwrap_or(100)).unwrap_or(100),
        )?),
        "service_pumps" => {
            let runtime = dev_console::service::pump_runtime(str_arg(args, "conf")?);
            let mut rows = ops::pumps_overview(str_arg(args, "db")?)?;
            for row in &mut rows {
                let id = row["id"].as_i64().unwrap_or(0);
                let (state, note) = runtime.get(&id).cloned().unwrap_or_else(|| ("chưa rõ".to_string(), String::new()));
                row["runtime_state"] = Value::String(state);
                row["runtime_note"] = Value::String(note);
            }
            to_value(rows)
        }
        "server_config" => dev_console::service::server_config(str_arg(args, "conf")?, args.get("show_password").and_then(Value::as_bool).unwrap_or(false)),
        "cloud_check" => dev_console::service::cloud_check(str_arg(args, "conf")?, args.get("db").and_then(Value::as_str)),
        "outbox_overview" => ops::outbox_overview(str_arg(args, "db")?),
        "outbox_retry" => to_value(ops::outbox_retry(str_arg(args, "db")?, int_arg(args, "id"))?),
        "dashboard" => ops::dashboard(str_arg(args, "db")?),
        "sessions" => to_value(ops::session_list(
            str_arg(args, "db")?,
            int_arg(args, "pump_id"),
            args.get("state").and_then(Value::as_str).map(str::to_string),
            int_arg(args, "limit").unwrap_or(50),
        )?),
        "session_detail" => ops::session_detail(str_arg(args, "db")?, int_arg(args, "session_id").ok_or("thiếu `session_id`")?),
        "db_overview" => ops::db_overview(str_arg(args, "db")?),
        other => Err(format!("không có công cụ `{other}`")),
    }
}

fn handle(request: &Value) -> Option<Value> {
    let id = request.get("id").cloned()?; // thông báo (không có id) thì không trả lời
    let method = request.get("method").and_then(Value::as_str).unwrap_or("");
    let result = match method {
        "initialize" => json!({
            "protocolVersion": request.pointer("/params/protocolVersion").and_then(Value::as_str).unwrap_or("2024-11-05"),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "fuel-station-dev", "version": "0.1.0" },
        }),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => {
            let name = request.pointer("/params/name").and_then(Value::as_str).unwrap_or("");
            let args = request.pointer("/params/arguments").cloned().unwrap_or(json!({}));
            match call(name, &args) {
                Ok(value) => json!({ "content": [{ "type": "text", "text": serde_json::to_string_pretty(&value).unwrap_or_default() }] }),
                Err(error) => json!({ "isError": true, "content": [{ "type": "text", "text": error }] }),
            }
        }
        "ping" => json!({}),
        _ => return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("không hỗ trợ {method}") } })),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn main() {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines().map_while(Result::ok) {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(request) = serde_json::from_str::<Value>(&line) else { continue };
        if let Some(response) = handle(&request) {
            let _ = writeln!(stdout, "{response}");
            let _ = stdout.flush();
        }
    }
}
