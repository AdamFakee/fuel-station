//! Đường truyền byte tới bộ số: mở cổng serial 9600 8N1, gửi byte, đọc byte có thời gian chờ.
//!
//! [`Transport`] là một trait nhỏ **nội bộ của adapter** (không phải port của lõi): tách riêng để `driver` test được bằng bản giả, không cần
//! cổng COM thật. Chỉ [`SerialTransport`] chạm vào phần cứng.

use std::io::{ErrorKind as IoErrorKind, Read, Write};
use std::time::Duration;

use serialport::SerialPort;
use station_core::{DurationMs, PortError, PortResult};

/// Tốc độ mặc định của bộ số (phần mềm hãng dùng 9600 8N1).
pub const DEFAULT_BAUD: u32 = 9600;

/// Gửi và nhận byte thô.
pub trait Transport: Send {
    /// Gửi hết `bytes`.
    ///
    /// # Errors
    /// `Unavailable` nếu cổng không ghi được (rút cáp, cổng bị đóng).
    fn write_all(&mut self, bytes: &[u8]) -> PortResult<()>;

    /// Đọc những byte đang có, chờ tối đa `timeout`. Trả **rỗng** khi hết giờ mà chưa có gì (bình thường, không phải lỗi).
    ///
    /// # Errors
    /// `Unavailable` nếu cổng đọc lỗi.
    fn read(&mut self, timeout: DurationMs) -> PortResult<Vec<u8>>;

    /// Bỏ các byte đã nhận mà chưa ai đọc (phản hồi muộn của lệnh trước), để không nhầm với phản hồi của lệnh sắp gửi.
    ///
    /// # Errors
    /// `Unavailable` nếu cổng lỗi.
    fn discard_input(&mut self) -> PortResult<()>;
}

/// Cổng serial thật.
pub struct SerialTransport {
    port: Box<dyn SerialPort>,
}

impl SerialTransport {
    /// Mở cổng `com_port` (ví dụ `COM7`) ở tốc độ `baud`, 8 bit dữ liệu, không kiểm tra chẵn lẻ, 1 bit dừng.
    ///
    /// # Errors
    /// `Unavailable` nếu không mở được cổng (không tồn tại, đang bị chương trình khác giữ).
    pub fn open(com_port: &str, baud: u32) -> PortResult<Self> {
        let port = serialport::new(com_port, baud)
            .data_bits(serialport::DataBits::Eight)
            .parity(serialport::Parity::None)
            .stop_bits(serialport::StopBits::One)
            .flow_control(serialport::FlowControl::None)
            .timeout(Duration::from_millis(100))
            .open()
            .map_err(|error| {
                PortError::unavailable(format!("không mở được cổng {com_port}: {error}"))
                    .with_source(error)
            })?;
        Ok(Self { port })
    }
}

fn io_error(what: &str, error: std::io::Error) -> PortError {
    PortError::unavailable(format!("{what}: {error}")).with_source(error)
}

impl Transport for SerialTransport {
    fn write_all(&mut self, bytes: &[u8]) -> PortResult<()> {
        self.port
            .write_all(bytes)
            .map_err(|error| io_error("ghi cổng serial lỗi", error))?;
        self.port
            .flush()
            .map_err(|error| io_error("xả cổng serial lỗi", error))
    }

    fn read(&mut self, timeout: DurationMs) -> PortResult<Vec<u8>> {
        self.port
            .set_timeout(Duration::from_millis(timeout.0))
            .map_err(|error| PortError::unavailable(format!("đặt thời gian chờ lỗi: {error}")))?;
        let mut buffer = [0u8; 256];
        match self.port.read(&mut buffer) {
            Ok(count) => Ok(buffer.get(..count).unwrap_or_default().to_vec()),
            Err(error) if error.kind() == IoErrorKind::TimedOut => Ok(Vec::new()),
            Err(error) => Err(io_error("đọc cổng serial lỗi", error)),
        }
    }

    fn discard_input(&mut self) -> PortResult<()> {
        self.port
            .clear(serialport::ClearBuffer::Input)
            .map_err(|error| PortError::unavailable(format!("xóa bộ đệm nhận lỗi: {error}")))
    }
}
