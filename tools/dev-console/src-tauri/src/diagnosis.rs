//! Chẩn đoán kết nối tới server: biến kết quả thô của hai lần thăm dò (`/healthz` và danh mục bằng khóa API) thành một kết luận
//! cụ thể kèm cách xử lý, thay cho nhãn chung chung "mất kết nối" hay "khóa sai".
//!
//! Hàm thuần, không gọi mạng: `service::cloud_check` thăm dò rồi đưa kết quả vào đây.

use serde_json::{Value, json};

/// Kết quả thô của một lần gọi HTTP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Probe {
    /// Server trả 2xx.
    Ok,
    /// Server trả mã trạng thái lỗi.
    Status(u16),
    /// Không nói chuyện được với server (DNS, từ chối kết nối, quá giờ, TLS...). Kèm loại lỗi và nội dung gốc.
    Transport { kind: TransportKind, message: String },
}

/// Nhóm lỗi đường truyền, rút gọn từ `ureq::ErrorKind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportKind {
    /// Không phân giải được tên miền.
    Dns,
    /// Địa chỉ `server_url` sai định dạng.
    BadUrl,
    /// Kết nối thất bại hoặc lỗi đọc ghi (chi tiết ở nội dung gốc).
    Connection,
    /// Loại khác.
    Other,
}

/// Kết luận: `level` là `ok`, `warning` hoặc `error`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnosis {
    /// Mã ổn định để giao diện và test dùng.
    pub code: &'static str,
    /// `ok`, `warning`, `error`.
    pub level: &'static str,
    /// Một câu nói rõ chuyện gì đang xảy ra.
    pub title: String,
    /// Nên làm gì.
    pub hint: String,
}

impl Diagnosis {
    fn new(code: &'static str, level: &'static str, title: &str, hint: &str) -> Self {
        Self { code, level, title: title.to_string(), hint: hint.to_string() }
    }

    /// Dạng JSON trả cho giao diện.
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({ "code": self.code, "level": self.level, "title": self.title, "hint": self.hint })
    }
}

/// Đổi `ureq::Error::Transport` thành [`Probe`].
#[must_use]
pub fn probe_from_transport(kind: ureq::ErrorKind, message: String) -> Probe {
    let kind = match kind {
        ureq::ErrorKind::Dns => TransportKind::Dns,
        ureq::ErrorKind::InvalidUrl | ureq::ErrorKind::UnknownScheme => TransportKind::BadUrl,
        ureq::ErrorKind::ConnectionFailed | ureq::ErrorKind::Io | ureq::ErrorKind::ProxyConnect => TransportKind::Connection,
        _ => TransportKind::Other,
    };
    Probe::Transport { kind, message }
}

fn transport(kind: TransportKind, message: &str) -> Diagnosis {
    let lower = message.to_lowercase();
    match kind {
        TransportKind::Dns => Diagnosis::new(
            "dns",
            "error",
            "Không tìm thấy địa chỉ server",
            "Kiểm tra server_url trong edge.conf (gõ sai tên miền?) và kết nối mạng, DNS của mini server.",
        ),
        TransportKind::BadUrl => Diagnosis::new(
            "bad_url",
            "error",
            "server_url sai định dạng",
            "server_url phải bắt đầu bằng http:// hoặc https://, ví dụ https://server.example.com.",
        ),
        TransportKind::Connection | TransportKind::Other => {
            if lower.contains("certificate") || lower.contains("tls") || lower.contains("ssl") || lower.contains("handshake") {
                Diagnosis::new(
                    "tls",
                    "error",
                    "Lỗi chứng chỉ bảo mật (https)",
                    "Chứng chỉ của server hết hạn, không khớp tên miền, hoặc đồng hồ mini server lệch. Kiểm tra ngày giờ máy và chứng chỉ.",
                )
            } else if lower.contains("refused") || lower.contains("10061") {
                Diagnosis::new(
                    "refused",
                    "error",
                    "Server từ chối kết nối",
                    "Máy chủ đang tắt, hoặc sai cổng trong server_url. Kiểm tra dịch vụ backend đang chạy và cổng đúng.",
                )
            } else if lower.contains("timed out") || lower.contains("timeout") || lower.contains("10060") {
                Diagnosis::new(
                    "timeout",
                    "error",
                    "Quá thời gian chờ server",
                    "Mạng chặn hoặc quá chậm (tường lửa, mất Internet). Thử mở địa chỉ server bằng trình duyệt trên cùng mini server.",
                )
            } else {
                Diagnosis::new("unreachable", "error", "Không kết nối được tới server", "Xem nội dung lỗi gốc bên dưới; kiểm tra mạng và server_url.")
            }
        }
    }
}

fn status_error(code: u16, healthz: bool) -> Diagnosis {
    match code {
        401 => Diagnosis::new(
            "key_invalid",
            "error",
            "Khóa API không được chấp nhận (401)",
            "Khóa trong edge.conf sai, đã bị cấp lại hoặc thu hồi, hoặc trạm xăng đang ngừng hoạt động. \
             So 7 ký tự cuối của khóa bên dưới với cột Khóa API của trạm trên trang admin. Khác nhau: chạy set-token với khóa mới. \
             Giống nhau mà vẫn lỗi: khóa đã bị thu hồi, hãy cấp khóa mới trên admin.",
        ),
        403 => Diagnosis::new(
            "forbidden",
            "error",
            "Server từ chối quyền truy cập (403)",
            "Khóa hợp lệ nhưng không được phép gọi chức năng này. Kiểm tra trạm trên admin còn hoạt động không.",
        ),
        404 if healthz => Diagnosis::new(
            "not_backend",
            "error",
            "Địa chỉ này không phải backend của hệ thống (404)",
            "Server trả được nhưng không có /healthz. Kiểm tra server_url có trỏ đúng backend, đúng cổng, không bị nhầm sang trang web admin.",
        ),
        404 => Diagnosis::new(
            "catalog_missing",
            "error",
            "Server không có đường dẫn đồng bộ (404)",
            "Backend phiên bản cũ hoặc server_url sai. Kiểm tra phiên bản backend đã cập nhật.",
        ),
        429 => Diagnosis::new("rate_limited", "warning", "Server đang giới hạn số lần gọi (429)", "Đợi một lúc rồi thử lại."),
        500..=599 => Diagnosis::new(
            "server_error",
            "error",
            "Server đang lỗi nội bộ",
            "Lỗi nằm ở phía server, không phải khóa hay mạng của trạm. Báo bộ phận vận hành server và xem nhật ký backend.",
        ),
        _ => Diagnosis::new("unexpected_status", "warning", &format!("Server trả mã {code} không như dự kiến"), "Xem nhật ký backend."),
    }
}

/// Kết luận từ hai lần thăm dò. `catalog` là `None` khi chưa thăm dò được (server không tới được).
#[must_use]
pub fn diagnose(health: &Probe, catalog: Option<&Probe>) -> Diagnosis {
    match health {
        Probe::Transport { kind, message } => return transport(*kind, message),
        Probe::Status(code) => return status_error(*code, true),
        Probe::Ok => {}
    }
    match catalog {
        Some(Probe::Transport { kind, message }) => transport(*kind, message),
        Some(Probe::Status(code)) => status_error(*code, false),
        Some(Probe::Ok) => Diagnosis::new("ok", "ok", "Kết nối tốt, khóa API hợp lệ", "Không cần làm gì."),
        None => Diagnosis::new("unknown", "warning", "Chưa kiểm tra được khóa API", "Chạy lại kiểm tra."),
    }
}

/// 7 ký tự cuối của khóa, để đối chiếu với trang admin (admin cũng chỉ hiện 7 ký tự này). Khóa ngắn hơn thì không hiện gì.
#[must_use]
pub fn key_tail(token: &str) -> Option<String> {
    let chars: Vec<char> = token.trim().chars().collect();
    (chars.len() >= 12).then(|| chars[chars.len() - 7..].iter().collect())
}

/// Các dòng nhật ký dịch vụ báo lỗi nói chuyện với server, mới nhất ở cuối, tối đa `max` dòng.
#[must_use]
pub fn server_errors_in_log(lines: &[String], max: usize) -> Vec<String> {
    let mut found: Vec<String> = lines
        .iter()
        .filter(|l| {
            let lower = l.to_lowercase();
            (lower.contains("heartbeat lỗi") || lower.contains("kéo từ server lỗi") || lower.contains("lỗi xác thực") || lower.contains("401"))
                && !lower.contains("[info")
        })
        .cloned()
        .collect();
    let skip = found.len().saturating_sub(max);
    found.drain(..skip);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(kind: TransportKind, msg: &str) -> Probe {
        Probe::Transport { kind, message: msg.to_string() }
    }

    #[test]
    fn a_healthy_server_with_a_good_key_is_ok() {
        let d = diagnose(&Probe::Ok, Some(&Probe::Ok));
        assert_eq!((d.code, d.level), ("ok", "ok"));
    }

    #[test]
    fn a_401_on_the_catalog_means_the_key_and_tells_how_to_check() {
        let d = diagnose(&Probe::Ok, Some(&Probe::Status(401)));
        assert_eq!((d.code, d.level), ("key_invalid", "error"));
        assert!(d.hint.contains("7 ký tự cuối"));
    }

    #[test]
    fn a_dead_server_is_not_blamed_on_the_key() {
        let d = diagnose(&t(TransportKind::Connection, "Connect error: No connection could be made (os error 10061)"), None);
        assert_eq!(d.code, "refused");
        let d = diagnose(&t(TransportKind::Dns, "failed to lookup address"), None);
        assert_eq!(d.code, "dns");
        let d = diagnose(&t(TransportKind::Connection, "timed out reading response"), None);
        assert_eq!(d.code, "timeout");
        let d = diagnose(&t(TransportKind::Connection, "invalid peer certificate: Expired"), None);
        assert_eq!(d.code, "tls");
        let d = diagnose(&t(TransportKind::BadUrl, "relative URL without a base"), None);
        assert_eq!(d.code, "bad_url");
    }

    #[test]
    fn healthz_404_means_wrong_address_but_catalog_404_means_old_backend() {
        assert_eq!(diagnose(&Probe::Status(404), None).code, "not_backend");
        assert_eq!(diagnose(&Probe::Ok, Some(&Probe::Status(404))).code, "catalog_missing");
    }

    #[test]
    fn server_errors_are_the_servers_fault() {
        assert_eq!(diagnose(&Probe::Status(502), None).code, "server_error");
        assert_eq!(diagnose(&Probe::Ok, Some(&Probe::Status(500))).code, "server_error");
    }

    #[test]
    fn the_key_tail_is_seven_chars_and_never_for_short_values() {
        assert_eq!(key_tail("edge_abcdefghijklmnopqrstuvwxyz123456789"), Some("3456789".to_string()));
        assert_eq!(key_tail("short"), None);
    }

    #[test]
    fn only_server_related_error_lines_are_kept_newest_last() {
        let lines: Vec<String> = [
            "[INFO ] đồng bộ: xong một chu kỳ",
            "[WARN ] heartbeat lỗi: 401",
            "[WARN ] đồng bộ: kéo từ server lỗi: Unavailable",
            "[ERROR] topology: chưa chạy được trụ 1",
            "[WARN ] heartbeat lỗi: connection refused",
        ]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
        let found = server_errors_in_log(&lines, 2);
        assert_eq!(found.len(), 2);
        assert!(found[1].contains("connection refused"));
    }
}
