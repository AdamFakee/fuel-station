//! `topology-planner`: Hàm thuần: kiểm tra cấu hình trạm từ server (trụ, cảm biến, máy chấm công) và so khớp với các trụ đang chạy để biết cần bật, dừng hay nối lại gì.
//!
//! # Input
//! - [`PumpConfig`]: cấu hình mong muốn (từ DB): mỗi trụ có một cảm biến ([`SensorConfig`]: serial, cổng COM, baud) và một máy chấm công
//!   ([`TerminalConfig`]: IP, cổng, tài khoản, mật khẩu).
//! - [`RunningPump`]: trạng thái đang chạy: trụ nào đang có task, đang dùng cấu hình nào, và hoạt động hiện tại ([`PumpActivity`]).
//!
//! # Output
//! - [`validate`]: `Ok` hoặc danh sách [`ConfigError`] (từ chối cả bản, không áp nửa vời).
//! - [`plan`]: `Vec<TopologyAction>`: `StartPump`, `StopPump`, `RestartSensorLink`, `ReconnectTerminal`, `PushFullCatalog`.
//!
//! # Không làm
//! - Mở cổng COM hay kết nối máy chấm công (việc của `edge-service`).
//! - Đọc DB hay đồng hồ.
//! - Dừng một trụ đang bơm: chỉ dừng khi đã khóa.
//!
//! # An toàn khi áp thay đổi
//! Thay đổi chỉ có hiệu lực khi trụ ở trạng thái an toàn (xem [`PumpActivity`]). Chưa an toàn thì [`plan`] **không** sinh lệnh: lần
//! so khớp sau (khi trụ đã rảnh) sẽ sinh. Nhờ vậy không cần hàng đợi "việc chờ" riêng.
//!
//! [`plan`] giả định cấu hình đã qua [`validate`].
//!
//! Chi tiết ở `README.md` cùng thư mục.

#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]
// FSM: match phải liệt kê hết các trạng thái và sự kiện, không dùng `_ =>`, để thêm biến thể mới thì trình biên dịch báo chỗ cần sửa.
#![warn(
    clippy::wildcard_enum_match_arm,
    clippy::match_wildcard_for_single_variants
)]

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::Hash;

use station_core::{PumpId, SensorSerial, TerminalId};
use thiserror::Error;

/// Mật khẩu máy chấm công. `Debug` luôn in `***` để không lọt ra log.
#[derive(Clone, PartialEq, Eq)]
pub struct Password(String);

impl Password {
    /// Tạo từ chuỗi.
    pub fn new(secret: impl Into<String>) -> Self {
        Self(secret.into())
    }

    /// Lấy giá trị thật. Chỉ gọi ở chỗ cần đăng nhập vào máy chấm công, không bao giờ để ghi log.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Password {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Password(***)")
    }
}

/// Cảm biến của một trụ (bộ số Montech, nói chuyện qua cổng COM).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SensorConfig {
    /// Serial bộ số, dùng để đóng khung lệnh.
    pub serial: SensorSerial,
    /// Cổng COM, ví dụ `COM7`. Mỗi trụ một cổng riêng.
    pub com_port: String,
    /// Tốc độ baud.
    pub baud: u32,
}

/// Máy chấm công của một trụ (IP tĩnh trong mạng LAN).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalConfig {
    /// Mã máy do server cấp, ví dụ `T1`.
    pub id: TerminalId,
    /// Địa chỉ IP.
    pub host: String,
    /// Cổng (hợp lệ từ 1 đến 65535; dùng `u32` để bắt được giá trị sai đọc từ DB).
    pub port: u32,
    /// Dùng https hay không.
    pub https: bool,
    /// Tên đăng nhập.
    pub username: String,
    /// Mật khẩu.
    pub password: Password,
}

/// Cấu hình mong muốn của một trụ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PumpConfig {
    /// Mã trụ do server cấp.
    pub id: PumpId,
    /// Tên trụ, ví dụ `Trụ 1`.
    pub name: String,
    /// Trụ có được bật hay không.
    pub enabled: bool,
    /// Cảm biến. `None` là cấu hình thiếu (bị [`validate`] từ chối).
    pub sensor: Option<SensorConfig>,
    /// Máy chấm công. `None` là cấu hình thiếu (bị [`validate`] từ chối).
    pub terminal: Option<TerminalConfig>,
}

/// Trụ đang làm gì, quyết định thay đổi nào được áp ngay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PumpActivity {
    /// Trụ đã khóa, không có phiên nào đang chờ: áp mọi thay đổi được.
    Idle,
    /// Trụ đã khóa nhưng đang có phiên chờ ghép cặp (đã quẹt một bên, chờ bên kia).
    SessionPending,
    /// Trụ đang bơm (đã mở khóa).
    Pumping,
}

/// Một trụ đang chạy, với cấu hình đã áp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningPump {
    /// Mã trụ.
    pub id: PumpId,
    /// Cảm biến đang dùng.
    pub sensor: SensorConfig,
    /// Máy chấm công đang nối.
    pub terminal: TerminalConfig,
    /// Hoạt động hiện tại.
    pub activity: PumpActivity,
}

/// Một lỗi trong cấu hình từ server.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConfigError {
    /// Hai trụ cùng mã.
    #[error("trụ {pump:?} xuất hiện nhiều hơn một lần")]
    DuplicatePumpId {
        /// Mã trụ bị trùng.
        pump: PumpId,
    },
    /// Trụ chưa có cảm biến.
    #[error("trụ {pump:?} chưa có cảm biến")]
    MissingSensor {
        /// Trụ thiếu cảm biến.
        pump: PumpId,
    },
    /// Trụ chưa có máy chấm công.
    #[error("trụ {pump:?} chưa có máy chấm công")]
    MissingTerminal {
        /// Trụ thiếu máy chấm công.
        pump: PumpId,
    },
    /// Cổng COM rỗng.
    #[error("trụ {pump:?} có cổng COM rỗng")]
    EmptyComPort {
        /// Trụ có cổng COM rỗng.
        pump: PumpId,
    },
    /// Hai trụ cùng serial cảm biến.
    #[error("serial cảm biến {serial:?} dùng cho cả trụ {first:?} và {second:?}")]
    DuplicateSensorSerial {
        /// Serial bị trùng.
        serial: SensorSerial,
        /// Trụ khai báo trước.
        first: PumpId,
        /// Trụ khai báo sau.
        second: PumpId,
    },
    /// Hai trụ cùng cổng COM.
    #[error("cổng COM {com_port} dùng cho cả trụ {first:?} và {second:?}")]
    DuplicateComPort {
        /// Cổng COM bị trùng (đã chuẩn hóa chữ hoa).
        com_port: String,
        /// Trụ khai báo trước.
        first: PumpId,
        /// Trụ khai báo sau.
        second: PumpId,
    },
    /// Hai trụ dùng chung một máy chấm công.
    #[error("máy chấm công {terminal:?} dùng cho cả trụ {first:?} và {second:?}")]
    SharedTerminal {
        /// Máy bị dùng chung.
        terminal: TerminalId,
        /// Trụ khai báo trước.
        first: PumpId,
        /// Trụ khai báo sau.
        second: PumpId,
    },
    /// Hai máy chấm công cùng địa chỉ.
    #[error("máy chấm công {first:?} và {second:?} cùng địa chỉ {host}:{port}")]
    DuplicateTerminalAddress {
        /// IP trùng.
        host: String,
        /// Cổng trùng.
        port: u32,
        /// Máy khai báo trước.
        first: TerminalId,
        /// Máy khai báo sau.
        second: TerminalId,
    },
    /// Địa chỉ không phải IP hợp lệ.
    #[error("máy chấm công {terminal:?} có địa chỉ không hợp lệ: {host:?}")]
    InvalidHost {
        /// Máy có địa chỉ sai.
        terminal: TerminalId,
        /// Địa chỉ đã nhận.
        host: String,
    },
    /// Cổng ngoài khoảng 1 đến 65535.
    #[error("máy chấm công {terminal:?} có cổng không hợp lệ: {port}")]
    InvalidPort {
        /// Máy có cổng sai.
        terminal: TerminalId,
        /// Cổng đã nhận.
        port: u32,
    },
}

/// Việc `edge-service` phải làm để đưa hệ thống đang chạy về đúng cấu hình.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TopologyAction {
    /// Mở cổng COM, nối máy chấm công, tạo task cho trụ.
    StartPump(PumpId),
    /// Dừng task, đóng COM, đóng luồng máy chấm công của trụ. Chỉ sinh khi trụ không đang bơm.
    StopPump(PumpId),
    /// Đóng rồi mở lại đường nối cảm biến (đổi COM, baud hoặc serial). Chỉ sinh khi trụ không đang bơm.
    RestartSensorLink(PumpId),
    /// Nối lại máy chấm công này (đổi địa chỉ, tài khoản, mật khẩu...). Chỉ sinh khi không có phiên đang chờ.
    ReconnectTerminal(TerminalId),
    /// Máy chấm công mới (chưa có trong hệ thống đang chạy): đẩy TOÀN BỘ danh mục xuống, không chỉ thay đổi mới.
    PushFullCatalog(TerminalId),
}

/// Chuẩn hóa tên cổng COM để so sánh: bỏ khoảng trắng hai đầu, chữ hoa (`com7` và `COM7` là một cổng trên Windows).
fn normalize_com(com_port: &str) -> String {
    com_port.trim().to_uppercase()
}

/// Ghi nhận `key` thuộc về `owner`. Trả về chủ cũ nếu đã có người giữ.
fn claim<K: Hash + Eq, V: Clone>(map: &mut HashMap<K, V>, key: K, owner: V) -> Option<V> {
    if let Some(previous) = map.get(&key) {
        return Some(previous.clone());
    }
    map.insert(key, owner);
    None
}

/// Kiểm tra cấu hình từ server. Trả về TOÀN BỘ lỗi tìm thấy (không dừng ở lỗi đầu), theo thứ tự trụ.
///
/// Có lỗi thì từ chối cả bản: không áp nửa vời.
///
/// # Errors
/// Danh sách [`ConfigError`] không rỗng nếu cấu hình sai.
pub fn validate(pumps: &[PumpConfig]) -> Result<(), Vec<ConfigError>> {
    let mut errors = Vec::new();
    let mut pump_ids: HashSet<PumpId> = HashSet::new();
    let mut serials: HashMap<SensorSerial, PumpId> = HashMap::new();
    let mut com_ports: HashMap<String, PumpId> = HashMap::new();
    let mut terminal_owners: HashMap<TerminalId, PumpId> = HashMap::new();
    let mut addresses: HashMap<(Ipv4, u32), TerminalId> = HashMap::new();

    for pump in pumps {
        if !pump_ids.insert(pump.id) {
            errors.push(ConfigError::DuplicatePumpId { pump: pump.id });
        }

        match &pump.sensor {
            None => errors.push(ConfigError::MissingSensor { pump: pump.id }),
            Some(sensor) => {
                if let Some(first) = claim(&mut serials, sensor.serial, pump.id) {
                    errors.push(ConfigError::DuplicateSensorSerial {
                        serial: sensor.serial,
                        first,
                        second: pump.id,
                    });
                }
                let com = normalize_com(&sensor.com_port);
                if com.is_empty() {
                    errors.push(ConfigError::EmptyComPort { pump: pump.id });
                } else if let Some(first) = claim(&mut com_ports, com.clone(), pump.id) {
                    errors.push(ConfigError::DuplicateComPort {
                        com_port: com,
                        first,
                        second: pump.id,
                    });
                }
            }
        }

        match &pump.terminal {
            None => errors.push(ConfigError::MissingTerminal { pump: pump.id }),
            Some(terminal) => {
                if let Some(first) = claim(&mut terminal_owners, terminal.id.clone(), pump.id) {
                    errors.push(ConfigError::SharedTerminal {
                        terminal: terminal.id.clone(),
                        first,
                        second: pump.id,
                    });
                }
                validate_terminal_address(terminal, &mut addresses, &mut errors);
            }
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Địa chỉ IPv4 đã tách thành 4 số.
type Ipv4 = [u8; 4];

/// Đọc địa chỉ IPv4 dạng `a.b.c.d` (mỗi số 0 đến 255). Tự đọc thay vì dùng `std::net` vì tầng thuần cấm `std::net` (xem `scripts/deps-rules.json`).
fn parse_ipv4(text: &str) -> Option<Ipv4> {
    let mut parts = text.trim().split('.');
    let mut octets = [0u8; 4];
    for octet in &mut octets {
        *octet = parts.next()?.parse::<u8>().ok()?;
    }
    if parts.next().is_some() {
        return None; // thừa phần
    }
    Some(octets)
}

/// Kiểm tra IP, cổng của một máy chấm công và phát hiện trùng địa chỉ với máy khác.
fn validate_terminal_address(
    terminal: &TerminalConfig,
    addresses: &mut HashMap<(Ipv4, u32), TerminalId>,
    errors: &mut Vec<ConfigError>,
) {
    let host = parse_ipv4(&terminal.host);
    if host.is_none() {
        errors.push(ConfigError::InvalidHost {
            terminal: terminal.id.clone(),
            host: terminal.host.clone(),
        });
    }
    let port_ok = (1..=65_535).contains(&terminal.port);
    if !port_ok {
        errors.push(ConfigError::InvalidPort {
            terminal: terminal.id.clone(),
            port: terminal.port,
        });
    }
    // Chỉ so trùng khi địa chỉ đã hợp lệ (địa chỉ sai đã được báo riêng).
    if let (Some(ip), true) = (host, port_ok) {
        if let Some(first) = claim(addresses, (ip, terminal.port), terminal.id.clone()) {
            errors.push(ConfigError::DuplicateTerminalAddress {
                host: terminal.host.clone(),
                port: terminal.port,
                first,
                second: terminal.id.clone(),
            });
        }
    }
}

/// Đường nối cảm biến và trụ có được đóng lại lúc này không: trụ phải đang khóa (không đang bơm).
const fn locked(activity: PumpActivity) -> bool {
    match activity {
        PumpActivity::Idle | PumpActivity::SessionPending => true,
        PumpActivity::Pumping => false,
    }
}

/// Có được nối lại máy chấm công lúc này không: không có phiên đang chờ ghép cặp.
const fn no_pending_session(activity: PumpActivity) -> bool {
    match activity {
        PumpActivity::Idle | PumpActivity::Pumping => true,
        PumpActivity::SessionPending => false,
    }
}

/// So khớp cấu hình mong muốn với các trụ đang chạy, trả về việc cần làm. Cấu hình phải đã qua [`validate`].
///
/// Hàm thuần. Chưa an toàn để áp (trụ đang bơm, hoặc có phiên đang chờ) thì không sinh lệnh; lần gọi sau sẽ sinh khi đã an toàn.
///
/// Thứ tự kết quả: theo thứ tự trụ trong cấu hình, rồi tới các trụ đang chạy mà cấu hình không còn.
#[must_use]
pub fn plan(desired: &[PumpConfig], running: &[RunningPump]) -> Vec<TopologyAction> {
    let running_by_id: HashMap<PumpId, &RunningPump> =
        running.iter().map(|pump| (pump.id, pump)).collect();
    let known_terminals: HashSet<&TerminalId> =
        running.iter().map(|pump| &pump.terminal.id).collect();
    let desired_ids: HashSet<PumpId> = desired.iter().map(|pump| pump.id).collect();

    let mut actions = Vec::new();

    for pump in desired {
        let running_pump = running_by_id.get(&pump.id).copied();
        plan_pump(pump, running_pump, &known_terminals, &mut actions);
    }

    // Trụ đang chạy nhưng cấu hình không còn: coi như bị tắt.
    for pump in running {
        if !desired_ids.contains(&pump.id) && locked(pump.activity) {
            actions.push(TopologyAction::StopPump(pump.id));
        }
    }
    actions
}

/// Việc cần làm cho một trụ có trong cấu hình.
fn plan_pump(
    desired: &PumpConfig,
    running: Option<&RunningPump>,
    known_terminals: &HashSet<&TerminalId>,
    actions: &mut Vec<TopologyAction>,
) {
    match (desired.enabled, running) {
        // Bật mà chưa chạy --> mở; máy chấm công mới thì đẩy toàn bộ danh mục.
        (true, None) => {
            let (Some(_sensor), Some(terminal)) = (&desired.sensor, &desired.terminal) else {
                return; // cấu hình thiếu: validate đã từ chối, không tự đoán
            };
            actions.push(TopologyAction::StartPump(desired.id));
            if !known_terminals.contains(&terminal.id) {
                actions.push(TopologyAction::PushFullCatalog(terminal.id.clone()));
            }
        }
        // Tắt mà chưa chạy --> không làm gì.
        (false, None) => {}
        // Tắt mà đang chạy --> dừng, nhưng chỉ khi đã khóa (đang bơm thì chờ).
        (false, Some(running)) => {
            if locked(running.activity) {
                actions.push(TopologyAction::StopPump(desired.id));
            }
        }
        // Bật và đang chạy --> so khớp cấu hình.
        (true, Some(running)) => plan_running_pump(desired, running, known_terminals, actions),
    }
}

/// Trụ bật và đang chạy: so cảm biến và máy chấm công với bản đang dùng.
fn plan_running_pump(
    desired: &PumpConfig,
    running: &RunningPump,
    known_terminals: &HashSet<&TerminalId>,
    actions: &mut Vec<TopologyAction>,
) {
    if let Some(sensor) = &desired.sensor {
        if *sensor != running.sensor && locked(running.activity) {
            actions.push(TopologyAction::RestartSensorLink(desired.id));
        }
    }
    if let Some(terminal) = &desired.terminal {
        if *terminal != running.terminal && no_pending_session(running.activity) {
            actions.push(TopologyAction::ReconnectTerminal(terminal.id.clone()));
            if !known_terminals.contains(&terminal.id) {
                actions.push(TopologyAction::PushFullCatalog(terminal.id.clone()));
            }
        }
    }
}

#[cfg(test)]
mod tests;
