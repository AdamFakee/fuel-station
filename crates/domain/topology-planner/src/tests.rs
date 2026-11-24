//! Unit test của `topology-planner`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

use super::*;

fn sensor(serial: u32, com_port: &str) -> SensorConfig {
    SensorConfig {
        serial: SensorSerial(serial),
        com_port: com_port.to_string(),
        baud: 9600,
    }
}

fn terminal(id: &str, host: &str, port: u32) -> TerminalConfig {
    TerminalConfig {
        id: TerminalId::new(id),
        host: host.to_string(),
        port,
        https: false,
        username: "admin".to_string(),
        password: Password::new("secret-pass"),
    }
}

/// Trụ `n` hợp lệ: COM `COM{n}`, serial `1000 + n`, máy chấm công `T{n}` ở `192.168.1.{n}`.
fn pump(n: i64) -> PumpConfig {
    let index = u32::try_from(n).expect("n nhỏ");
    PumpConfig {
        id: PumpId(n),
        name: format!("Trụ {n}"),
        enabled: true,
        sensor: Some(sensor(1000 + index, &format!("COM{n}"))),
        terminal: Some(terminal(&format!("T{n}"), &format!("192.168.1.{n}"), 80)),
    }
}

fn three_pumps() -> Vec<PumpConfig> {
    vec![pump(1), pump(2), pump(3)]
}

/// Bản đang chạy khớp đúng cấu hình `config`, ở hoạt động `activity`.
fn running_as(config: &PumpConfig, activity: PumpActivity) -> RunningPump {
    RunningPump {
        id: config.id,
        sensor: config.sensor.clone().expect("có cảm biến"),
        terminal: config.terminal.clone().expect("có máy chấm công"),
        activity,
    }
}

fn all_running(configs: &[PumpConfig]) -> Vec<RunningPump> {
    configs
        .iter()
        .map(|config| running_as(config, PumpActivity::Idle))
        .collect()
}

fn errors_of(pumps: &[PumpConfig]) -> Vec<ConfigError> {
    validate(pumps).expect_err("đáng lẽ bị từ chối")
}

// ---- validate ----------------------------------------------------------------------------------

/// cấu hình mẫu 3 trụ hợp lệ
#[test]
fn accepts_three_pumps_each_with_one_sensor_and_one_terminal() {
    assert_eq!(validate(&three_pumps()), Ok(()));
}

/// thiếu cảm biến hoặc máy chấm công
#[test]
fn rejects_pump_without_sensor_or_terminal() {
    let mut pumps = three_pumps();
    pumps[0].sensor = None;
    pumps[1].terminal = None;

    let errors = errors_of(&pumps);

    assert_eq!(
        errors,
        vec![
            ConfigError::MissingSensor { pump: PumpId(1) },
            ConfigError::MissingTerminal { pump: PumpId(2) },
        ]
    );
}

/// hai trụ cùng serial nhưng khác cổng COM là hợp lệ (cảm biến nhận diện theo cổng COM + serial)
#[test]
fn accepts_same_serial_on_different_com_ports() {
    let mut pumps = three_pumps();
    pumps[2].sensor = Some(sensor(1001, "COM3")); // cùng serial của trụ 1 nhưng cổng riêng

    assert_eq!(validate(&pumps), Ok(()));
}

/// hai trụ dùng chung một máy chấm công
#[test]
fn rejects_two_pumps_sharing_one_terminal() {
    let mut pumps = three_pumps();
    pumps[1].terminal = Some(terminal("T1", "192.168.1.2", 80)); // cùng mã T1 với trụ 1

    assert_eq!(
        errors_of(&pumps),
        vec![ConfigError::SharedTerminal {
            terminal: TerminalId::new("T1"),
            first: PumpId(1),
            second: PumpId(2),
        }]
    );
}

/// IP, cổng sai định dạng; com_port rỗng
#[test]
fn rejects_invalid_host_port_or_empty_com_port() {
    let mut pumps = three_pumps();
    pumps[0].terminal = Some(terminal("T1", "khong-phai-ip", 80));
    pumps[1].terminal = Some(terminal("T2", "192.168.1.2", 0));
    pumps[2].sensor = Some(sensor(1003, "   "));

    let errors = errors_of(&pumps);

    assert_eq!(
        errors,
        vec![
            ConfigError::InvalidHost {
                terminal: TerminalId::new("T1"),
                host: "khong-phai-ip".to_string()
            },
            ConfigError::InvalidPort {
                terminal: TerminalId::new("T2"),
                port: 0
            },
            ConfigError::EmptyComPort { pump: PumpId(3) },
        ]
    );
}

/// cổng lớn hơn 65535 cũng sai
#[test]
fn rejects_port_above_65535() {
    let mut pumps = three_pumps();
    pumps[0].terminal = Some(terminal("T1", "192.168.1.1", 65_536));

    assert_eq!(
        errors_of(&pumps),
        vec![ConfigError::InvalidPort {
            terminal: TerminalId::new("T1"),
            port: 65_536
        }]
    );
}

/// mỗi trụ một cổng COM riêng: hai trụ cùng COM thì từ chối
#[test]
fn rejects_two_pumps_sharing_one_com_port() {
    let mut pumps = three_pumps();
    pumps[1].sensor = Some(sensor(1002, "com1")); // COM1 viết thường vẫn là cổng của trụ 1

    assert_eq!(
        errors_of(&pumps),
        vec![ConfigError::DuplicateComPort {
            com_port: "COM1".to_string(),
            first: PumpId(1),
            second: PumpId(2),
        }]
    );
}

/// hai máy chấm công cùng địa chỉ thì từ chối
#[test]
fn rejects_two_terminals_with_same_host_and_port() {
    let mut pumps = three_pumps();
    pumps[1].terminal = Some(terminal("T2", "192.168.1.1", 80)); // cùng địa chỉ với T1

    assert_eq!(
        errors_of(&pumps),
        vec![ConfigError::DuplicateTerminalAddress {
            host: "192.168.1.1".to_string(),
            port: 80,
            first: TerminalId::new("T1"),
            second: TerminalId::new("T2"),
        }]
    );
}

/// cùng IP nhưng khác cổng là hai máy khác nhau
#[test]
fn accepts_same_host_with_different_ports() {
    let mut pumps = three_pumps();
    pumps[1].terminal = Some(terminal("T2", "192.168.1.1", 8080));

    assert_eq!(validate(&pumps), Ok(()));
}

/// báo hết mọi lỗi một lượt, không dừng ở lỗi đầu
#[test]
fn reports_every_error_not_just_the_first() {
    let mut pumps = three_pumps();
    pumps[0].sensor = None;
    pumps[1].terminal = None;
    pumps[2].sensor = Some(sensor(1001, "COM1"));

    // Trụ 3 trùng cả serial (1001) lẫn COM1 của... trụ 1 đã thiếu cảm biến nên không còn giữ chỗ.
    let errors = errors_of(&pumps);

    assert_eq!(errors.len(), 2, "lỗi: {errors:?}");
}

/// hai trụ cùng mã
#[test]
fn rejects_duplicate_pump_id() {
    let pumps = vec![pump(1), pump(1)];

    assert!(errors_of(&pumps).contains(&ConfigError::DuplicatePumpId { pump: PumpId(1) }));
}

// ---- plan: bật, tắt ----------------------------------------------------------------------------

/// trụ bật mà chưa chạy thì StartPump
#[test]
fn starts_enabled_pump_that_is_not_running() {
    let desired = vec![pump(1)];

    let actions = plan(&desired, &[]);

    assert_eq!(
        actions,
        vec![
            TopologyAction::StartPump(PumpId(1)),
            TopologyAction::PushFullCatalog(TerminalId::new("T1")),
        ]
    );
}

/// trụ tắt mà chưa chạy thì không làm gì
#[test]
fn does_nothing_for_disabled_pump_that_is_not_running() {
    let mut disabled = pump(1);
    disabled.enabled = false;

    assert!(plan(&[disabled], &[]).is_empty());
}

/// tắt trụ: chỉ dừng khi đã khóa
#[test]
fn stops_disabled_pump_only_after_it_is_locked() {
    let mut desired = pump(1);
    let running = running_as(&desired, PumpActivity::Idle);
    desired.enabled = false;

    assert_eq!(
        plan(&[desired.clone()], &[running]),
        vec![TopologyAction::StopPump(PumpId(1))]
    );

    // Có phiên đang chờ nhưng trụ vẫn khóa: dừng được
    let waiting = running_as(&desired, PumpActivity::SessionPending);
    assert_eq!(
        plan(&[desired], &[waiting]),
        vec![TopologyAction::StopPump(PumpId(1))]
    );
}

/// đang bơm thì KHÔNG dừng, chờ
#[test]
fn waits_while_pump_is_pumping_instead_of_stopping() {
    let mut desired = pump(1);
    let running = running_as(&desired, PumpActivity::Pumping);
    desired.enabled = false;

    assert!(plan(&[desired], &[running]).is_empty());
}

/// trụ bị gỡ khỏi cấu hình thì cũng dừng (khi đã khóa), đang bơm thì chờ
#[test]
fn stops_pump_removed_from_config_only_when_locked() {
    let removed = pump(9);

    let idle = vec![running_as(&removed, PumpActivity::Idle)];
    assert_eq!(plan(&[], &idle), vec![TopologyAction::StopPump(PumpId(9))]);

    let pumping = vec![running_as(&removed, PumpActivity::Pumping)];
    assert!(plan(&[], &pumping).is_empty());
}

// ---- plan: đổi cấu hình ------------------------------------------------------------------------

/// đổi COM hoặc baud: mở lại, chỉ khi đã khóa
#[test]
fn restarts_sensor_link_when_com_or_baud_changes_and_locked() {
    let original = pump(1);

    // Đổi COM
    let mut new_com = original.clone();
    new_com.sensor = Some(sensor(1001, "COM9"));
    assert_eq!(
        plan(
            &[new_com.clone()],
            &[running_as(&original, PumpActivity::Idle)]
        ),
        vec![TopologyAction::RestartSensorLink(PumpId(1))]
    );

    // Đổi baud
    let mut new_baud = original.clone();
    new_baud.sensor.as_mut().expect("có cảm biến").baud = 19_200;
    assert_eq!(
        plan(
            &[new_baud],
            &[running_as(&original, PumpActivity::SessionPending)]
        ),
        vec![TopologyAction::RestartSensorLink(PumpId(1))]
    );

    // Đang bơm: chưa được đóng cổng, chờ
    assert!(plan(&[new_com], &[running_as(&original, PumpActivity::Pumping)]).is_empty());
}

/// đổi IP hoặc mật khẩu: nối lại máy chấm công đó
#[test]
fn reconnects_terminal_when_host_or_password_changes() {
    let original = pump(1);

    let mut new_host = original.clone();
    new_host.terminal = Some(terminal("T1", "192.168.1.50", 80));
    assert_eq!(
        plan(
            &[new_host.clone()],
            &[running_as(&original, PumpActivity::Idle)]
        ),
        vec![TopologyAction::ReconnectTerminal(TerminalId::new("T1"))]
    );

    let mut new_password = original.clone();
    new_password.terminal.as_mut().expect("có máy").password = Password::new("mat-khau-moi");
    assert_eq!(
        plan(
            &[new_password],
            &[running_as(&original, PumpActivity::Pumping)]
        ),
        vec![TopologyAction::ReconnectTerminal(TerminalId::new("T1"))]
    );

    // Có phiên đang chờ ghép cặp: chưa nối lại
    assert!(
        plan(
            &[new_host],
            &[running_as(&original, PumpActivity::SessionPending)]
        )
        .is_empty()
    );
}

/// máy chấm công mới: đẩy toàn bộ danh mục
#[test]
fn pushes_full_catalog_to_new_terminal() {
    // Given: trụ 1, 2 đang chạy; trụ 3 (máy T3) mới thêm
    let desired = three_pumps();
    let running = all_running(&desired[..2]);

    // When
    let actions = plan(&desired, &running);

    // Then: chỉ máy mới nhận toàn bộ danh mục
    assert_eq!(
        actions,
        vec![
            TopologyAction::StartPump(PumpId(3)),
            TopologyAction::PushFullCatalog(TerminalId::new("T3")),
        ]
    );
}

/// trụ đổi sang một máy chấm công khác (mã khác): nối lại và đẩy toàn bộ danh mục cho máy đó
#[test]
fn switching_a_pump_to_a_new_terminal_reconnects_and_pushes_full_catalog() {
    let original = pump(1);
    let mut changed = original.clone();
    changed.terminal = Some(terminal("T9", "192.168.1.99", 80));

    let actions = plan(&[changed], &[running_as(&original, PumpActivity::Idle)]);

    assert_eq!(
        actions,
        vec![
            TopologyAction::ReconnectTerminal(TerminalId::new("T9")),
            TopologyAction::PushFullCatalog(TerminalId::new("T9")),
        ]
    );
}

/// khớp rồi thì không làm gì
#[test]
fn no_actions_when_running_state_matches() {
    let desired = three_pumps();
    let running = all_running(&desired);

    assert!(plan(&desired, &running).is_empty());
}

/// cấu hình thiếu (chưa qua validate) thì không mở trụ nửa vời
#[test]
fn does_not_start_a_pump_with_missing_sensor_or_terminal() {
    let mut no_sensor = pump(1);
    no_sensor.sensor = None;
    let mut no_terminal = pump(2);
    no_terminal.terminal = None;

    assert!(plan(&[no_sensor, no_terminal], &[]).is_empty());
}

// ---- bí mật ------------------------------------------------------------------------------------

/// Debug của cấu hình không in mật khẩu
#[test]
fn never_includes_terminal_password_in_debug_output() {
    let desired = pump(1);
    let running = running_as(&desired, PumpActivity::Idle);

    let text = format!("{desired:?} {running:?}");

    assert!(
        !text.contains("secret-pass"),
        "mật khẩu lọt ra Debug: {text}"
    );
    assert!(text.contains("Secret(***)"));
    // Giá trị thật vẫn lấy được ở nơi cần đăng nhập
    assert_eq!(
        desired.terminal.expect("có máy").password.expose(),
        "secret-pass"
    );
}

/// trụ đã tắt không chạy nên thiếu máy chấm công cũng không làm cả cấu hình bị từ chối
#[test]
fn a_disabled_pump_does_not_need_a_complete_config() {
    let mut broken = pump(2);
    broken.enabled = false;
    broken.terminal = None;

    assert_eq!(validate(&[pump(1), broken]), Ok(()));
}
