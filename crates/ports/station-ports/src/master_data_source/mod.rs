//! `MasterDataSource`: kéo thay đổi từ server kể từ một cursor. Chỉ đọc.
//!
//! Server là nơi DUY NHẤT sửa danh mục (tài xế, xe, thẻ, ảnh mặt) và cấu hình trạm (trụ, cảm biến, máy chấm công): không có xung đột hai chiều,
//! server luôn thắng theo `version`. Một `Change` mang bản ghi kèm `version`; `PartyRepo::apply` chỉ áp bản mới hơn bản đang có.

use station_core::{
    CredentialId, CredentialStatus, Method, PartyId, Person, PortResult, PumpId, Secret,
    SensorSerial, TerminalId,
};

/// Mốc "đã kéo tới đâu". Chuỗi mờ (opaque): chỉ server hiểu, ta lưu và gửi lại nguyên văn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor(pub String);

/// Người hoặc xe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyRecord {
    /// Thông tin người hoặc xe (gồm trạng thái và hiệu lực).
    pub person: Person,
    /// Biển số (chỉ xe).
    pub plate: Option<String>,
    /// Mã bên server.
    pub cloud_id: String,
    /// Phiên bản bản ghi.
    pub version: u64,
}

/// Một phương tiện xác thực.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialRecord {
    /// Mã credential.
    pub id: CredentialId,
    /// Chủ sở hữu.
    pub party_id: PartyId,
    /// Cách xác thực.
    pub method: Method,
    /// Mã số: cardNo (thẻ) hoặc employeeNo (mặt, vân tay).
    pub external_id: String,
    /// Còn dùng hay đã thu hồi. Thu hồi là thay đổi trạng thái, không phải xóa bản ghi.
    pub status: CredentialStatus,
    /// Mã bên server.
    pub cloud_id: String,
    /// Phiên bản bản ghi.
    pub version: u64,
}

/// Nơi lấy ảnh mặt: server cấp URL hoặc gửi luôn dữ liệu.
#[derive(Clone, PartialEq, Eq)]
pub enum FaceSource {
    /// Adapter tải về từ URL này.
    Url(String),
    /// Dữ liệu ảnh gửi kèm.
    Bytes(Vec<u8>),
}

/// Viết tay để thông báo lỗi và nhật ký không bao giờ chứa dữ liệu ảnh: chỉ in kích thước.
impl std::fmt::Debug for FaceSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Url(url) => f.debug_tuple("Url").field(url).finish(),
            Self::Bytes(bytes) => write!(f, "Bytes({} byte)", bytes.len()),
        }
    }
}

/// Ảnh mặt của một credential `Face`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceRecord {
    /// Credential mặt mà ảnh thuộc về.
    pub credential_id: CredentialId,
    /// Nguồn ảnh.
    pub source: FaceSource,
    /// Phiên bản bản ghi.
    pub version: u64,
}

/// Cấu hình một trụ (ghi chú, bật/tắt...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PumpRecord {
    /// Mã trụ do server cấp.
    pub id: PumpId,
    /// Tên, ví dụ `Trụ 1`.
    pub name: String,
    /// Ghi chú.
    pub note: Option<String>,
    /// Bật hay tắt.
    pub enabled: bool,
    /// Mã bên server.
    pub cloud_id: String,
    /// Phiên bản bản ghi.
    pub version: u64,
}

/// Cảm biến (bộ số Montech) của một trụ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SensorRecord {
    /// Serial bộ số.
    pub serial: SensorSerial,
    /// Trụ mà cảm biến gắn vào.
    pub pump_id: PumpId,
    /// Cổng COM.
    pub com_port: String,
    /// Tốc độ baud.
    pub baud: u32,
    /// Mã bên server.
    pub cloud_id: String,
    /// Phiên bản bản ghi.
    pub version: u64,
}

/// Máy chấm công của một trụ. `Debug` không in mật khẩu (kiểu [`Secret`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalRecord {
    /// Mã máy do server cấp.
    pub id: TerminalId,
    /// Trụ mà máy gắn vào.
    pub pump_id: PumpId,
    /// Địa chỉ IP.
    pub host: String,
    /// Cổng.
    pub port: u32,
    /// Dùng https hay không.
    pub https: bool,
    /// Tên đăng nhập.
    pub username: String,
    /// Mật khẩu, server gửi kèm (mạng LAN).
    pub password: Secret,
    /// Số lần người vận hành đã yêu cầu "đẩy lại toàn bộ" cho máy này. Số TĂNG so với bản đang có thì trạm đẩy lại mọi người xuống máy.
    pub resync_seq: u64,
    /// Mã bên server.
    pub cloud_id: String,
    /// Phiên bản bản ghi.
    pub version: u64,
}

/// Một thứ cấu hình trạm bị gỡ khỏi server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Removed {
    /// Trụ bị gỡ.
    Pump(PumpId),
    /// Cảm biến của trụ này bị gỡ (mỗi trụ đúng một cảm biến; serial có thể trùng giữa các trụ nên không dùng làm khóa).
    Sensor(PumpId),
    /// Máy chấm công bị gỡ.
    Terminal(TerminalId),
}

/// Loại bản ghi đã bị xóa trên server (server chỉ nhắc lại mã bên server, không gửi dữ liệu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoneKind {
    /// Tài xế hoặc xe: trạm đánh dấu ngưng hoạt động và gỡ khỏi máy chấm công.
    Party,
    /// Thẻ, mặt: trạm thu hồi và gỡ khỏi máy chấm công.
    Credential,
    /// Trụ.
    Pump,
    /// Cảm biến.
    Sensor,
    /// Máy chấm công.
    Terminal,
}

/// Một thay đổi từ server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Bản ghi bị xóa trên server, nhận ra bằng mã bên server (`cloud_id`).
    Gone {
        /// Loại bản ghi.
        kind: GoneKind,
        /// Mã bên server.
        cloud_id: String,
        /// Phiên bản ghi nhận lúc xóa.
        version: u64,
    },
    /// Người hoặc xe được thêm hoặc sửa (kể cả đổi trạng thái thành bị cấm).
    Party(PartyRecord),
    /// Credential được thêm hoặc sửa (kể cả thu hồi).
    Credential(CredentialRecord),
    /// Ảnh mặt được thêm hoặc đổi.
    Face(FaceRecord),
    /// Cấu hình trụ.
    Pump(PumpRecord),
    /// Cấu hình cảm biến.
    Sensor(SensorRecord),
    /// Cấu hình máy chấm công.
    Terminal(TerminalRecord),
    /// Cấu hình trạm bị gỡ.
    Removed(Removed),
}

/// Một lô thay đổi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullBatch {
    /// Các thay đổi trong lô, theo thứ tự server gửi.
    pub changes: Vec<Change>,
    /// Cursor để kéo lô kế tiếp. Chỉ được lưu **sau khi** đã áp cả lô thành công.
    pub next_cursor: Cursor,
    /// Còn lô nữa không (kéo tiếp ngay, không đợi chu kỳ sau).
    pub has_more: bool,
}

/// Nguồn danh mục từ server.
pub trait MasterDataSource: Send + Sync {
    /// Kéo lô thay đổi kế tiếp kể từ `since` (`None` là chưa kéo lần nào: lấy từ đầu).
    ///
    /// Kéo lại cùng `since` cho cùng kết quả (không có tác dụng phụ ở phía ta).
    ///
    /// # Errors
    /// `Unavailable` hoặc `Timeout` khi chưa có mạng (lần chạy đầu cũng vậy: chờ rồi thử lại theo lùi lịch, không phải lỗi nghiêm trọng);
    /// `InvalidData` khi dữ liệu server gửi sai định dạng.
    fn pull(&self, since: Option<&Cursor>) -> PortResult<PullBatch>;
}

#[cfg(test)]
mod tests;
