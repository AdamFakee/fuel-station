//! Đổi qua lại giữa kiểu của các FSM, của port và của `topology-planner`.
//!
//! Port không được phụ thuộc FSM nên mỗi bên có kiểu riêng, hình dạng giống nhau theo ý đồ; `edge-service` là nơi duy nhất biết cả hai và đổi.

use pump_fsm::{DeviceStatus, PromptKind, PumpCommand};
use station_ports::announcer::Prompt;
use station_ports::party_repo::PumpSetup;
use station_ports::pump_driver::{DriverCommand, DriverState};
use topology_planner::{PumpConfig, SensorConfig, TerminalConfig};

/// Lệnh của FSM sang lệnh của port `PumpDriver`.
pub(crate) const fn to_driver_command(command: PumpCommand) -> DriverCommand {
    match command {
        PumpCommand::RemoteOn => DriverCommand::RemoteOn,
        PumpCommand::RemoteOff => DriverCommand::RemoteOff,
        PumpCommand::AllowOn => DriverCommand::AllowOn,
        PumpCommand::AllowOff => DriverCommand::AllowOff,
        PumpCommand::SetLimit(ml) => DriverCommand::SetLimit(ml),
        PumpCommand::ReadStatus => DriverCommand::ReadStatus,
    }
}

/// Lệnh của port sang lệnh của FSM (dùng khi bộ số xác nhận một lệnh).
pub(crate) const fn from_driver_command(command: DriverCommand) -> PumpCommand {
    match command {
        DriverCommand::RemoteOn => PumpCommand::RemoteOn,
        DriverCommand::RemoteOff => PumpCommand::RemoteOff,
        DriverCommand::AllowOn => PumpCommand::AllowOn,
        DriverCommand::AllowOff => PumpCommand::AllowOff,
        DriverCommand::SetLimit(ml) => PumpCommand::SetLimit(ml),
        DriverCommand::ReadStatus => PumpCommand::ReadStatus,
    }
}

/// Trạng thái vật lý của port sang trạng thái FSM hiểu (đang khởi động và chờ đều là rảnh).
pub(crate) const fn device_status(state: DriverState) -> DeviceStatus {
    match state {
        DriverState::Starting | DriverState::Waiting => DeviceStatus::Idle,
        DriverState::Pumping => DeviceStatus::Pumping,
        DriverState::Finished => DeviceStatus::Finished,
    }
}

/// Loại thông báo của FSM sang thông báo của port `Announcer`.
pub(crate) const fn prompt_for(kind: PromptKind) -> Prompt {
    match kind {
        PromptKind::Ready => Prompt::Ready,
        PromptKind::RemindPrompt => Prompt::RemindToStart,
        PromptKind::Idle => Prompt::Locked,
        PromptKind::Timeout => Prompt::Timeout,
        PromptKind::Error => Prompt::Error,
    }
}

/// Cấu hình trạm đọc từ DB sang kiểu của `topology-planner`.
pub(crate) fn to_topology(setup: &PumpSetup) -> PumpConfig {
    PumpConfig {
        id: setup.pump.id,
        name: setup.pump.name.clone(),
        enabled: setup.pump.enabled,
        sensor: setup.sensor.as_ref().map(|sensor| SensorConfig {
            serial: sensor.serial,
            com_port: sensor.com_port.clone(),
            baud: sensor.baud,
        }),
        terminal: setup.terminal.as_ref().map(|terminal| TerminalConfig {
            id: terminal.id.clone(),
            host: terminal.host.clone(),
            port: terminal.port,
            https: terminal.https,
            username: terminal.username.clone(),
            password: terminal.password.clone(),
        }),
    }
}
