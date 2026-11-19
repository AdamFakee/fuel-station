//! Nói chuyện với bộ số bằng lệnh có kiểu: "mở khoá", "khoá", "đọc trạng thái".

use std::time::{SystemTime, UNIX_EPOCH};

use montech_codec::{
    FrameError, Header, Request, Response, StatusReport, decode_response, encode_request,
};

use crate::transport::{Transport, TransportError};

#[derive(Debug, thiserror::Error)]
pub enum LinkError {
    #[error("lỗi đường truyền: {0}")]
    Transport(#[from] TransportError),
    #[error("khung không hợp lệ: {0}")]
    Frame(#[from] FrameError),
    #[error("bộ số từ chối lệnh {cmd:#04X} (status {status})")]
    Rejected { cmd: u8, status: u8 },
    #[error("phản hồi không đúng loại mong đợi")]
    UnexpectedResponse,
}

pub struct PumpLink<T> {
    transport: T,
    serial: u32,
}

impl<T: Transport> PumpLink<T> {
    pub fn new(transport: T, serial: u32) -> Self {
        Self { transport, serial }
    }

    async fn call(&mut self, request: Request) -> Result<Response, LinkError> {
        let header = Header {
            serial: self.serial,
            epoch: now_epoch(),
        };
        let reply = self
            .transport
            .exchange(&encode_request(header, &request))
            .await?;
        Ok(decode_response(&reply)?)
    }

    /// Gửi lệnh và đòi phản hồi "thành công".
    async fn call_ack(&mut self, request: Request) -> Result<(), LinkError> {
        match self.call(request).await? {
            Response::Ack(ack) if ack.is_ok() => Ok(()),
            Response::Ack(ack) => Err(LinkError::Rejected {
                cmd: ack.cmd,
                status: ack.status,
            }),
            _ => Err(LinkError::UnexpectedResponse),
        }
    }

    /// Mở khoá cho đúng một lượt: điều khiển từ xa ON, đặt lít, cho phép mở van.
    pub async fn enable(&mut self, limit_ml: u32) -> Result<(), LinkError> {
        self.call_ack(Request::RemoteControl { on: true }).await?;
        self.call_ack(Request::SetLimitMl(limit_ml)).await?;
        self.call_ack(Request::AllowPump { allow: true }).await
    }

    /// Khoá cột bơm. Luôn bật lại điều khiển từ xa trước, để khoá được cả khi bộ số vừa
    /// khởi động lại và đang ở chế độ thủ công.
    pub async fn lock(&mut self) -> Result<(), LinkError> {
        self.call_ack(Request::RemoteControl { on: true }).await?;
        self.call_ack(Request::AllowPump { allow: false }).await
    }

    pub async fn read_status(&mut self) -> Result<StatusReport, LinkError> {
        match self.call(Request::ReadStatus).await? {
            Response::Status(report) => Ok(report),
            _ => Err(LinkError::UnexpectedResponse),
        }
    }
}

fn now_epoch() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as u32)
        .unwrap_or(0)
}
