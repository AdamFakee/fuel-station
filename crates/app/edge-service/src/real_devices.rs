//! Thiết bị thật: cài [`DeviceFactory`] bằng cổng COM (bộ số Montech) và ISAPI (máy chấm công Hikvision).
//!
//! **Chưa chạy trên thiết bị thật** (xem README của `adapter-montech-serial` và `adapter-hikvision`): phần này chỉ ghép các adapter đã có.

use std::collections::HashMap;
use std::sync::Arc;

use adapter_hikvision::{
    BeepAudio, HikvisionAnnouncer, HikvisionIdentitySource, HikvisionTerminalAdmin, Http,
    TerminalEndpoint, UreqHttp, UreqImageFetcher,
};
use adapter_montech_serial::{MontechPumpDriver, SerialTransport};
use station_core::{DurationMs, PortError, PortResult, PumpId, TerminalId};
use station_ports::announcer::Announcer;
use station_ports::clock::Clock;
use station_ports::identity_source::IdentitySource;
use station_ports::master_data_source::{SensorRecord, TerminalRecord};
use station_ports::pump_driver::PumpDriver;
use station_ports::terminal_admin::TerminalAdmin;

use crate::wiring::DeviceFactory;

/// Chờ trước khi nối lại luồng sự kiện đã đứt.
const RECONNECT_DELAY: DurationMs = DurationMs(5_000);

/// Tạo thiết bị thật.
pub struct RealDevices {
    clock: Arc<dyn Clock>,
    /// Múi giờ của máy chấm công so với UTC, phút (Việt Nam: 420).
    utc_offset_minutes: i32,
}

impl RealDevices {
    /// `clock` dùng cho epoch gửi kèm lệnh bộ số và giờ nhận sự kiện.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>, utc_offset_minutes: i32) -> Self {
        Self {
            clock,
            utc_offset_minutes,
        }
    }
}

/// Địa chỉ và tài khoản của một máy chấm công, từ cấu hình trạm.
fn endpoint(terminal: &TerminalRecord) -> PortResult<TerminalEndpoint> {
    let port = u16::try_from(terminal.port).map_err(|_| {
        PortError::invalid_data(format!(
            "máy {} có cổng không hợp lệ: {}",
            terminal.id.as_str(),
            terminal.port
        ))
    })?;
    Ok(TerminalEndpoint {
        host: terminal.host.clone(),
        port,
        https: terminal.https,
        username: terminal.username.clone(),
        password: terminal.password.clone(),
    })
}

impl DeviceFactory for RealDevices {
    fn pump_driver(&self, sensor: &SensorRecord) -> PortResult<Box<dyn PumpDriver>> {
        let transport = SerialTransport::open(&sensor.com_port, sensor.baud)?;
        Ok(Box::new(MontechPumpDriver::new(
            transport,
            sensor.serial.0,
            Arc::clone(&self.clock),
        )))
    }

    fn identity_source(&self, terminal: &TerminalRecord) -> PortResult<Box<dyn IdentitySource>> {
        let stream = UreqHttp::new(endpoint(terminal)?);
        Ok(Box::new(HikvisionIdentitySource::start(
            terminal.id.clone(),
            Box::new(stream),
            Arc::clone(&self.clock),
            RECONNECT_DELAY,
        )))
    }

    fn announcer(&self, pump: PumpId, terminal: &TerminalRecord) -> PortResult<Arc<dyn Announcer>> {
        let http: Arc<dyn Http> = Arc::new(UreqHttp::new(endpoint(terminal)?));
        let mut pumps = HashMap::new();
        pumps.insert(pump, http);
        Ok(Arc::new(HikvisionAnnouncer::new(
            pumps,
            Arc::new(BeepAudio),
        )))
    }

    fn terminal_admin(&self, terminals: &[TerminalRecord]) -> PortResult<Arc<dyn TerminalAdmin>> {
        let mut connections: HashMap<TerminalId, Arc<dyn Http>> = HashMap::new();
        for terminal in terminals {
            connections.insert(
                terminal.id.clone(),
                Arc::new(UreqHttp::new(endpoint(terminal)?)),
            );
        }
        Ok(Arc::new(HikvisionTerminalAdmin::new(
            connections,
            Arc::new(UreqImageFetcher),
            self.utc_offset_minutes,
        )))
    }
}
