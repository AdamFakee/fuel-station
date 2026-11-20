//! Tách khung từ dòng byte và nhận biết "echo" của bộ chuyển USB-RS485.
//!
//! # Echo là gì và vì sao nguy hiểm
//! Một số bộ chuyển USB-RS485 tự nghe lại chính nó: mọi khung ta gửi đều quay về đầu đọc. Phản hồi thành công của vài lệnh lại **giống hệt**
//! khung gửi đi (`0x02` cho phép, `0x01` tắt, `0x05` in), nên echo bị nhầm thành "bộ số đã xác nhận" (xem `docs/02-montech-protocol.md` mục 6.8).
//!
//! # Cách xử lý
//! - Lệnh đọc (`0x06`) không bao giờ có phản hồi giống khung gửi (phản hồi dài 37 byte Data, khung gửi có 9). Nên nếu đọc trạng thái mà nhận về đúng khung
//!   mình vừa gửi thì chắc chắn là echo: [`EchoState::Present`].
//! - Khi có echo, khung giống hệt khung gửi bị bỏ, và các lệnh mà phản hồi thật cũng giống hệt khung gửi ([`is_ambiguous_under_echo`]) bị từ chối
//!   (không thể phân biệt, "khóa điều khiển" như phần mềm của hãng).

use montech_codec::{PumpPermission, RemoteControl, Request};

/// Biết bộ chuyển có echo hay chưa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EchoState {
    /// Chưa kiểm tra.
    Unknown,
    /// Đã kiểm tra: không echo.
    Absent,
    /// Đã thấy echo.
    Present,
}

/// Lệnh mà phản hồi thành công thật cũng **giống hệt** khung gửi đi (nên khi có echo không phân biệt được).
///
/// `RemoteControl::Off`, `PumpPermission::Allow` và `PrintReceipt` đều có Data là `0x00`, đúng bằng byte status "thành công".
pub(crate) const fn is_ambiguous_under_echo(request: Request) -> bool {
    match request {
        Request::SetRemoteControl(RemoteControl::Off)
        | Request::SetPumpPermission(PumpPermission::Allow)
        | Request::PrintReceipt => true,
        Request::SetRemoteControl(RemoteControl::On)
        | Request::SetPumpPermission(PumpPermission::Deny)
        | Request::SetVolumeMl(_)
        | Request::ReadStatus
        | Request::ReadExtendedStatus => false,
    }
}

/// Gom byte nhận được thành các khung `0x7E | Length | ... | CRC | 0x7F`.
///
/// Chịu được: khung bị cắt làm nhiều lần đọc, rác trước khung, và khung hỏng (sai độ dài hoặc thiếu `0x7F`) thì bỏ byte đầu rồi dò lại.
/// Không kiểm CRC ở đây (việc của `montech-codec`).
#[derive(Debug, Default)]
pub(crate) struct FrameScanner {
    buffer: Vec<u8>,
}

impl FrameScanner {
    /// Thêm byte vừa nhận.
    pub(crate) fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    /// Lấy khung hoàn chỉnh kế tiếp, nếu có.
    pub(crate) fn next_frame(&mut self) -> Option<Vec<u8>> {
        loop {
            // Bỏ rác đứng trước byte mở đầu.
            let start = self.buffer.iter().position(|&byte| byte == 0x7E)?;
            self.buffer.drain(..start);

            let length = usize::from(*self.buffer.get(1)?);
            let total = length + 3;
            if self.buffer.len() < total {
                return None; // chưa đủ, chờ lần đọc sau
            }
            if self.buffer.get(total - 1) == Some(&0x7F) {
                return Some(self.buffer.drain(..total).collect());
            }
            // Sai khung: byte 0x7E này không phải đầu khung thật, bỏ nó rồi dò tiếp.
            self.buffer.drain(..1);
        }
    }
}
