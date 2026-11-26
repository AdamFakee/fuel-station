//! Logic thuần của dev-console (không giao diện, không I/O): dựng kế hoạch đẩy người xuống máy chấm công, đọc thông tin máy, kiểm tra ảnh.
//! Tách riêng để test được bằng `cargo test` mà không cần cửa sổ.

use std::path::Path;

use adapter_cloud_http::{
    Catalog, CredentialMethod, CredentialState, PersonEntry, PersonKind, PersonStatus, TerminalEntry,
};
use serde::Serialize;
use adapter_hikvision::TerminalEndpoint;
use station_core::{Secret, TimeMs};
use station_ports::master_data_source::FaceSource;
use station_ports::terminal_admin::TerminalCommand;

/// Ảnh lớn hơn mức này thì cảnh báo (nhiều máy chấm công Hikvision chỉ nhận ảnh mặt tối đa khoảng 200 KB).
pub const FACE_SOFT_LIMIT_BYTES: usize = 200 * 1024;

/// Một bước của kế hoạch: nhãn cho người đọc và lệnh gửi xuống máy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// Mô tả bước, ví dụ `Thêm người DRV0001`.
    pub label: String,
    /// Lệnh gửi xuống máy.
    pub command: TerminalCommand,
}

fn step(label: impl Into<String>, command: TerminalCommand) -> Step {
    Step { label: label.into(), command }
}

fn seconds_to_time(seconds: u64) -> TimeMs {
    TimeMs(seconds.saturating_mul(1000))
}

/// Kế hoạch đẩy một người xuống máy chấm công. Cùng thứ tự với đồng bộ tự động của dịch vụ (`sync-planner`, mỗi lần đẩy ĐẶT LẠI cả người):
///
/// - Người **đang hoạt động**: thêm hoặc cập nhật người, xóa HẾT thẻ của người đó trên máy, thêm từng thẻ còn hiệu lực, rồi khuôn mặt (có mặt còn hiệu lực
///   kèm ảnh thì thêm; người không còn mặt nào còn hiệu lực mà từng có mặt thì xóa mặt). Không có lệnh xóa nào chạy SAU lệnh thêm của cùng số thẻ hay cùng mã
///   nhân viên, nên thu hồi rồi cấp lại đúng số thẻ, hoặc đổi ảnh, không làm mất thẻ hay ảnh mới.
/// - Người **bị cấm hoặc ngừng hoạt động**: gỡ khỏi máy ([`removal_plan`]), vì máy chấm công không được báo "hợp lệ" cho người đã bị cấm.
/// - Vân tay: chưa đẩy xuống máy được (cách đẩy mẫu vân tay qua ISAPI chưa kiểm chứng), nên bị bỏ qua.
#[must_use]
pub fn push_plan(person: &PersonEntry) -> Vec<Step> {
    match person.status {
        PersonStatus::Blocked | PersonStatus::Inactive => return removal_plan(person),
        PersonStatus::Active => {}
    }
    let code = person.code.clone();
    let mut steps = vec![
        step(
            format!("Thêm hoặc cập nhật người {code} ({})", person.name),
            TerminalCommand::UpsertPerson {
                employee_no: code.clone(),
                name: person.name.clone(),
                valid_from: person.valid_from.map(seconds_to_time),
                valid_to: person.valid_to.map(seconds_to_time),
            },
        ),
        step(
            "Xóa hết thẻ cũ của người trên máy",
            TerminalCommand::DeleteAllCards { employee_no: code.clone() },
        ),
    ];
    let mut cards: Vec<&str> = person
        .credentials
        .iter()
        .filter(|c| c.method == CredentialMethod::Card && c.status == CredentialState::Active)
        .map(|c| c.external_id.as_str())
        .collect();
    cards.sort_unstable();
    cards.dedup();
    for card in cards {
        steps.push(step(
            format!("Thêm thẻ {card}"),
            TerminalCommand::UpsertCard { employee_no: code.clone(), card_no: card.to_string() },
        ));
    }
    let faces = || person.credentials.iter().filter(|c| c.method == CredentialMethod::Face);
    let active_face = faces().filter(|c| c.status == CredentialState::Active).last();
    match active_face {
        Some(face) => {
            if let Some(image) = &face.image {
                steps.push(step(
                    format!("Thêm khuôn mặt ({image})"),
                    TerminalCommand::UpsertFace {
                        employee_no: code.clone(),
                        image: FaceSource::Url(format!("file:{image}")),
                    },
                ));
            }
        }
        // Không còn mặt nào hoạt động mà từng có mặt (đã thu hồi): xóa mặt trên máy.
        None if faces().next().is_some() => steps.push(step(
            "Xóa khuôn mặt đã thu hồi",
            TerminalCommand::DeleteFace { employee_no: code },
        )),
        None => {}
    }
    steps
}

/// Kế hoạch gỡ một người khỏi máy: xóa mặt, xóa từng thẻ, rồi xóa người (ngược thứ tự thêm, để không để thẻ mồ côi).
#[must_use]
pub fn removal_plan(person: &PersonEntry) -> Vec<Step> {
    let code = person.code.clone();
    let mut steps = Vec::new();
    if person.credentials.iter().any(|c| c.method == CredentialMethod::Face) {
        steps.push(step("Xóa khuôn mặt", TerminalCommand::DeleteFace { employee_no: code.clone() }));
    }
    for credential in person.credentials.iter().filter(|c| c.method == CredentialMethod::Card) {
        steps.push(step(
            format!("Xóa thẻ {}", credential.external_id),
            TerminalCommand::DeleteCard { card_no: credential.external_id.clone() },
        ));
    }
    steps.push(step(format!("Xóa người {code}"), TerminalCommand::DeletePerson { employee_no: code }));
    steps
}

/// Địa chỉ và tài khoản của một máy chấm công trong catalog.
///
/// # Errors
/// Thông báo cho người dùng nếu cổng không nằm trong 1 đến 65535 hoặc địa chỉ rỗng.
pub fn endpoint(terminal: &TerminalEntry) -> Result<TerminalEndpoint, String> {
    let port = u16::try_from(terminal.port)
        .ok()
        .filter(|port| *port > 0)
        .ok_or_else(|| format!("cổng {} không hợp lệ (1 đến 65535)", terminal.port))?;
    let host = terminal.host.trim();
    if host.is_empty() {
        return Err("địa chỉ máy chấm công đang trống".to_string());
    }
    Ok(TerminalEndpoint {
        host: host.to_string(),
        port,
        https: terminal.https,
        username: terminal.username.clone(),
        password: Secret::new(terminal.password.clone()),
    })
}

/// Thông tin cơ bản đọc từ `GET /ISAPI/System/deviceInfo`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DeviceInfo {
    /// Tên thiết bị.
    pub device_name: Option<String>,
    /// Kiểu máy.
    pub model: Option<String>,
    /// Số serial.
    pub serial_number: Option<String>,
    /// Phiên bản firmware.
    pub firmware: Option<String>,
}

/// Lấy nội dung thẻ XML đơn giản (`<tag>giá trị</tag>`), bỏ qua namespace.
fn xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml.get(start..)?.find(&format!("</{tag}>"))? + start;
    let value = xml.get(start..end)?.trim();
    (!value.is_empty()).then(|| value.to_string())
}

/// Đọc thông tin máy từ phản hồi `deviceInfo` (XML).
#[must_use]
pub fn parse_device_info(xml: &str) -> DeviceInfo {
    DeviceInfo {
        device_name: xml_tag(xml, "deviceName"),
        model: xml_tag(xml, "model"),
        serial_number: xml_tag(xml, "serialNumber"),
        firmware: xml_tag(xml, "firmwareVersion"),
    }
}

/// Cảnh báo về một ảnh mặt trước khi đẩy (không chặn: máy mới là bên quyết định chấp nhận hay không).
#[must_use]
pub fn image_warnings(bytes: &[u8]) -> Vec<String> {
    let mut warnings = Vec::new();
    if bytes.is_empty() {
        warnings.push("ảnh rỗng".to_string());
        return warnings;
    }
    if bytes.get(..2) != Some(&[0xFF, 0xD8]) {
        warnings.push("không phải ảnh JPEG (máy chấm công thường chỉ nhận JPEG)".to_string());
    }
    if bytes.len() > FACE_SOFT_LIMIT_BYTES {
        warnings.push(format!(
            "ảnh {} KB, lớn hơn 200 KB: nhiều máy sẽ từ chối, nên thu nhỏ trước",
            bytes.len() / 1024
        ));
    }
    warnings
}

/// Đọc catalog; chưa có tệp thì trả catalog rỗng (revision 0) để bắt đầu soạn.
///
/// # Errors
/// Thông báo cho người dùng nếu tệp có nhưng hỏng hoặc sai nội dung.
pub fn read_catalog(path: &Path) -> Result<Catalog, String> {
    if !path.exists() {
        return Ok(Catalog::default());
    }
    adapter_cloud_http::load_catalog(path).map_err(|error| error.to_string())
}

/// Kiểm tra rồi lưu catalog, tăng `revision` để `edge-service` thấy thay đổi ở lần đồng bộ kế tiếp.
/// Ghi vào tệp tạm rồi đổi tên, nên `edge-service` đang chạy không bao giờ đọc phải tệp ghi dở.
///
/// # Errors
/// Thông báo cho người dùng nếu nội dung sai hoặc không ghi được.
pub fn write_catalog(path: &Path, mut catalog: Catalog) -> Result<u64, String> {
    catalog.validate().map_err(|error| format!("catalog sai: {error}"))?;
    let current = if path.exists() { read_catalog(path)?.revision } else { 0 };
    catalog.revision = current.max(catalog.revision) + 1;
    let text = serde_json::to_string_pretty(&catalog).map_err(|error| error.to_string())?;
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, text).map_err(|error| format!("không ghi được {}: {error}", temp.display()))?;
    std::fs::rename(&temp, path).map_err(|error| format!("không thay được {}: {error}", path.display()))?;
    Ok(catalog.revision)
}

/// Mã tiếp theo chưa dùng cho một loại (`DRV0001`, `VEH0001`...), theo số lớn nhất đang có.
#[must_use]
pub fn next_code(people: &[PersonEntry], kind: PersonKind) -> String {
    let prefix = match kind {
        PersonKind::Driver => "DRV",
        PersonKind::Vehicle => "VEH",
    };
    let highest = people
        .iter()
        .filter(|p| p.kind == kind)
        .filter_map(|p| p.code.strip_prefix(prefix).and_then(|n| n.parse::<u32>().ok()))
        .max()
        .unwrap_or(0);
    format!("{prefix}{:04}", highest + 1)
}

#[cfg(test)]
mod tests {
    use adapter_cloud_http::CredentialEntry;

    use super::*;

    fn card(id: i64, number: &str, status: CredentialState) -> CredentialEntry {
        CredentialEntry { id, method: CredentialMethod::Card, external_id: number.to_string(), status, image: None, version: 1 }
    }

    fn face(id: i64, image: Option<&str>) -> CredentialEntry {
        CredentialEntry {
            id,
            method: CredentialMethod::Face,
            external_id: "DRV0001".to_string(),
            status: CredentialState::Active,
            image: image.map(str::to_string),
            version: 1,
        }
    }

    fn driver(status: PersonStatus, credentials: Vec<CredentialEntry>) -> PersonEntry {
        PersonEntry {
            id: 1001,
            kind: PersonKind::Driver,
            code: "DRV0001".to_string(),
            name: "Tuấn".to_string(),
            plate: None,
            status,
            valid_from: Some(100),
            valid_to: None,
            version: 1,
            credentials,
        }
    }

    fn commands(steps: &[Step]) -> Vec<&TerminalCommand> {
        steps.iter().map(|s| &s.command).collect()
    }

    /// người đang hoạt động: người, xóa hết thẻ cũ, từng thẻ, rồi mặt; hiệu lực đổi sang mili giây
    #[test]
    fn an_active_person_is_pushed_person_then_cards_then_face() {
        let person = driver(
            PersonStatus::Active,
            vec![face(2, Some("C:\\anh\\tuan.jpg")), card(1, "0001", CredentialState::Active)],
        );

        let steps = push_plan(&person);

        assert_eq!(
            commands(&steps),
            vec![
                &TerminalCommand::UpsertPerson {
                    employee_no: "DRV0001".to_string(),
                    name: "Tuấn".to_string(),
                    valid_from: Some(TimeMs(100_000)),
                    valid_to: None,
                },
                &TerminalCommand::DeleteAllCards { employee_no: "DRV0001".to_string() },
                &TerminalCommand::UpsertCard { employee_no: "DRV0001".to_string(), card_no: "0001".to_string() },
                &TerminalCommand::UpsertFace {
                    employee_no: "DRV0001".to_string(),
                    image: FaceSource::Url("file:C:\\anh\\tuan.jpg".to_string()),
                },
            ]
        );
        assert!(steps[0].label.contains("DRV0001"));
    }

    /// thẻ đã thu hồi không được gửi (xóa hết thẻ rồi chỉ thêm thẻ còn hiệu lực); mặt không ảnh thì chưa đẩy; vân tay bị bỏ qua
    #[test]
    fn revoked_cards_are_not_sent_faces_without_images_and_fingerprints_are_skipped() {
        let fingerprint = CredentialEntry {
            id: 9,
            method: CredentialMethod::Fingerprint,
            external_id: "DRV0001".to_string(),
            status: CredentialState::Active,
            image: None,
            version: 1,
        };
        let person = driver(PersonStatus::Active, vec![card(1, "OLD", CredentialState::Revoked), face(2, None), fingerprint]);

        let steps = push_plan(&person);

        assert_eq!(steps.len(), 2, "người + xóa hết thẻ");
        assert_eq!(steps[1].command, TerminalCommand::DeleteAllCards { employee_no: "DRV0001".to_string() });
    }

    /// thu hồi rồi cấp lại ĐÚNG số thẻ đó: máy phải còn thẻ, nên không có lệnh xóa thẻ nào đứng sau lệnh thêm thẻ
    #[test]
    fn re_issuing_a_revoked_card_number_never_deletes_it_after_adding_it() {
        let person = driver(
            PersonStatus::Active,
            vec![card(1, "C1", CredentialState::Revoked), card(2, "C1", CredentialState::Active)],
        );

        let steps = push_plan(&person);

        let cmds = commands(&steps);
        let add = cmds.iter().position(|c| matches!(c, TerminalCommand::UpsertCard { card_no, .. } if card_no == "C1")).expect("có thêm thẻ");
        assert!(
            cmds[add..].iter().all(|c| !matches!(c, TerminalCommand::DeleteCard { .. } | TerminalCommand::DeleteAllCards { .. })),
            "không lệnh xóa thẻ nào sau lệnh thêm: {cmds:?}"
        );
    }

    /// đổi ảnh (mặt cũ thu hồi, mặt mới hoạt động): chỉ thêm ảnh mới, không xóa mặt (lệnh xóa theo mã nhân viên sẽ xóa luôn ảnh mới)
    #[test]
    fn replacing_a_face_adds_the_new_image_and_never_deletes_the_face() {
        let mut old = face(1, Some("old.jpg"));
        old.status = CredentialState::Revoked;
        let person = driver(PersonStatus::Active, vec![old, face(2, Some("new.jpg"))]);

        let steps = push_plan(&person);

        assert!(steps.iter().any(|s| matches!(&s.command, TerminalCommand::UpsertFace { image: FaceSource::Url(u), .. } if u == "file:new.jpg")));
        assert!(!steps.iter().any(|s| matches!(s.command, TerminalCommand::DeleteFace { .. })));
    }

    /// gỡ ảnh (chỉ còn mặt đã thu hồi): xóa mặt khỏi máy
    #[test]
    fn removing_the_only_face_deletes_it() {
        let mut old = face(1, Some("old.jpg"));
        old.status = CredentialState::Revoked;
        let person = driver(PersonStatus::Active, vec![old]);

        let steps = push_plan(&person);

        assert!(steps.iter().any(|s| matches!(s.command, TerminalCommand::DeleteFace { .. })));
    }

    /// người bị cấm hoặc ngừng hoạt động thì gỡ khỏi máy, không thêm
    #[test]
    fn blocked_and_inactive_people_are_removed_not_pushed() {
        for status in [PersonStatus::Blocked, PersonStatus::Inactive] {
            let person = driver(status, vec![card(1, "0001", CredentialState::Active), face(2, Some("x.jpg"))]);

            let steps = push_plan(&person);

            assert_eq!(steps, removal_plan(&person));
            assert!(steps.iter().all(|s| !matches!(
                s.command,
                TerminalCommand::UpsertPerson { .. } | TerminalCommand::UpsertCard { .. } | TerminalCommand::UpsertFace { .. }
            )));
        }
    }

    /// gỡ: mặt, rồi từng thẻ, rồi người (ngược thứ tự thêm)
    #[test]
    fn removal_deletes_face_then_cards_then_person() {
        let person = driver(
            PersonStatus::Active,
            vec![card(1, "A", CredentialState::Active), card(2, "B", CredentialState::Revoked), face(3, Some("x.jpg"))],
        );

        let steps = removal_plan(&person);

        assert_eq!(
            commands(&steps),
            vec![
                &TerminalCommand::DeleteFace { employee_no: "DRV0001".to_string() },
                &TerminalCommand::DeleteCard { card_no: "A".to_string() },
                &TerminalCommand::DeleteCard { card_no: "B".to_string() },
                &TerminalCommand::DeletePerson { employee_no: "DRV0001".to_string() },
            ]
        );
    }

    /// người không có mặt thì không có bước xóa mặt
    #[test]
    fn removal_without_a_face_skips_the_face_step() {
        let steps = removal_plan(&driver(PersonStatus::Active, vec![card(1, "A", CredentialState::Active)]));

        assert_eq!(steps.len(), 2);
    }

    fn terminal(host: &str, port: u32) -> TerminalEntry {
        TerminalEntry {
            id: "T1".to_string(),
            host: host.to_string(),
            port,
            https: false,
            username: "admin".to_string(),
            password: "mat-khau".to_string(),
            version: 1,
        }
    }

    /// địa chỉ máy chấm công: hợp lệ, cổng sai, địa chỉ rỗng
    #[test]
    fn terminal_endpoints_are_validated() {
        let ok = endpoint(&terminal(" 192.168.1.101 ", 80)).expect("hợp lệ");
        assert_eq!((ok.host.as_str(), ok.port), ("192.168.1.101", 80));
        assert_eq!(ok.password.expose(), "mat-khau");

        assert!(endpoint(&terminal("192.168.1.101", 0)).expect_err("cổng 0").contains("không hợp lệ"));
        assert!(endpoint(&terminal("192.168.1.101", 70_000)).is_err());
        assert!(endpoint(&terminal("  ", 80)).expect_err("rỗng").contains("trống"));
    }

    /// đọc thông tin máy từ XML thật của ISAPI
    #[test]
    fn device_info_is_read_from_isapi_xml() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<DeviceInfo version="2.0" xmlns="http://www.isapi.org/ver20/XMLSchema">
<deviceName>Terminal Tram 1</deviceName>
<deviceID>abc</deviceID>
<model>DS-K1T343MWX</model>
<serialNumber>DS-K1T343MWX20230101V030400CHAB1234567</serialNumber>
<firmwareVersion>V3.4.0</firmwareVersion>
</DeviceInfo>"#;

        let info = parse_device_info(xml);

        assert_eq!(info.device_name.as_deref(), Some("Terminal Tram 1"));
        assert_eq!(info.model.as_deref(), Some("DS-K1T343MWX"));
        assert_eq!(info.firmware.as_deref(), Some("V3.4.0"));
        assert!(info.serial_number.expect("có").starts_with("DS-K1T343MWX"));
        assert_eq!(parse_device_info("<x/>"), DeviceInfo::default());
    }

    /// cảnh báo ảnh: rỗng, không phải JPEG, quá lớn; ảnh tốt thì không cảnh báo
    #[test]
    fn image_warnings_flag_empty_non_jpeg_and_oversized_images() {
        assert_eq!(image_warnings(&[0xFF, 0xD8, 0xFF, 0xD9]), Vec::<String>::new());
        assert_eq!(image_warnings(&[]), vec!["ảnh rỗng".to_string()]);
        assert!(image_warnings(b"\x89PNG....")[0].contains("không phải ảnh JPEG"));
        let mut big = vec![0xFF, 0xD8];
        big.resize(300 * 1024, 0);
        assert!(image_warnings(&big)[0].contains("lớn hơn 200 KB"));
    }

    /// mã tiếp theo theo số lớn nhất của đúng loại đó
    #[test]
    fn next_code_follows_the_highest_number_of_that_kind() {
        let mut people = vec![driver(PersonStatus::Active, vec![])];
        people[0].code = "DRV0007".to_string();
        let mut vehicle = driver(PersonStatus::Active, vec![]);
        vehicle.kind = PersonKind::Vehicle;
        vehicle.code = "VEH0002".to_string();
        people.push(vehicle);

        assert_eq!(next_code(&people, PersonKind::Driver), "DRV0008");
        assert_eq!(next_code(&people, PersonKind::Vehicle), "VEH0003");
        assert_eq!(next_code(&[], PersonKind::Driver), "DRV0001");
    }

    /// lưu catalog: tăng revision mỗi lần, từ chối nội dung sai, đọc lại đúng
    #[test]
    fn saving_a_catalog_bumps_the_revision_and_rejects_invalid_content() {
        let dir = std::env::temp_dir().join(format!("dev-console-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("tạo thư mục");
        let path = dir.join("catalog.json");
        let _ = std::fs::remove_file(&path);
        assert_eq!(read_catalog(&path).expect("chưa có tệp").revision, 0);

        let mut catalog = Catalog::default();
        catalog.people.push(driver(PersonStatus::Active, vec![card(1, "0001", CredentialState::Active)]));
        assert_eq!(write_catalog(&path, catalog.clone()).expect("lưu lần 1"), 1);
        assert_eq!(write_catalog(&path, catalog.clone()).expect("lưu lần 2"), 2);
        assert_eq!(read_catalog(&path).expect("đọc lại").people.len(), 1);

        catalog.people.push(catalog.people[0].clone());
        let error = write_catalog(&path, catalog).expect_err("trùng mã");
        assert!(error.contains("catalog sai"));
        assert_eq!(read_catalog(&path).expect("không đổi").revision, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Cách viết số thẻ khi nhập từ chuỗi hex dạng `79:7F:3B:E6` (UID đọc trên đầu đọc).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardFormat {
    /// Giữ nguyên các byte, viết liền, chữ hoa: `797F3BE6`.
    Hex,
    /// Số thập phân, byte đầu là byte cao: `79 7F 3B E6` thành `2038381542`.
    DecimalBigEndian,
    /// Số thập phân, byte đầu là byte thấp: `79 7F 3B E6` thành `3862658937` (cách nhiều máy Hikvision báo `cardNo`).
    DecimalLittleEndian,
}

impl CardFormat {
    /// Từ tên: `hex`, `dec_be`, `dec_le`.
    ///
    /// # Errors
    /// Thông báo nếu tên không hợp lệ.
    pub fn parse(name: &str) -> Result<Self, String> {
        match name {
            "hex" => Ok(Self::Hex),
            "dec_be" => Ok(Self::DecimalBigEndian),
            "dec_le" => Ok(Self::DecimalLittleEndian),
            other => Err(format!("kiểu số thẻ `{other}` không hợp lệ (hex, dec_be, dec_le)")),
        }
    }
}

/// Đổi UID dạng `79:7F:3B:E6` (dấu `:` hoặc `-` hoặc khoảng trắng, hoặc viết liền) sang số thẻ theo `format`.
///
/// # Errors
/// Thông báo nếu không phải 1 đến 8 byte hex.
pub fn card_number(uid: &str, format: CardFormat) -> Result<String, String> {
    let digits: String = uid.chars().filter(|c| !matches!(c, ':' | '-' | ' ')).collect();
    if digits.is_empty() || digits.len() % 2 != 0 || digits.len() > 16 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("UID `{uid}` không hợp lệ (cần 1 đến 8 byte hex)"));
    }
    let bytes: Vec<u8> = (0..digits.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&digits[i..i + 2], 16).map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;
    Ok(match format {
        CardFormat::Hex => digits.to_ascii_uppercase(),
        CardFormat::DecimalBigEndian => bytes.iter().fold(0u64, |acc, b| (acc << 8) | u64::from(*b)).to_string(),
        CardFormat::DecimalLittleEndian => bytes.iter().rev().fold(0u64, |acc, b| (acc << 8) | u64::from(*b)).to_string(),
    })
}

/// Tăng `version` của từng thực thể đã đổi so với bản `original` (thực thể mới có version 1), bỏ qua chính trường `version`.
pub fn bump_versions(original: &Catalog, catalog: &mut Catalog) {
    for pump in &mut catalog.pumps {
        let was = original.pumps.iter().find(|p| p.id == pump.id);
        if let Some(sensor) = &mut pump.sensor {
            let w = was.and_then(|p| p.sensor.as_ref());
            sensor.version = match w {
                Some(w) if SensorKey::of(w) == SensorKey::of(sensor) => w.version,
                Some(w) => w.version + 1,
                None => 1,
            };
        }
        if let Some(terminal) = &mut pump.terminal {
            let w = was.and_then(|p| p.terminal.as_ref());
            terminal.version = match w {
                Some(w) if TerminalKey::of(w) == TerminalKey::of(terminal) => w.version,
                Some(w) => w.version + 1,
                None => 1,
            };
        }
        let flat = |p: &adapter_cloud_http::PumpEntry| (p.id, p.name.clone(), p.note.clone(), p.enabled);
        pump.version = match was {
            Some(w) if flat(w) == flat(pump) => w.version,
            Some(w) => w.version + 1,
            None => 1,
        };
    }
    for person in &mut catalog.people {
        let was = original.people.iter().find(|p| p.id == person.id);
        for credential in &mut person.credentials {
            let w = was.and_then(|p| p.credentials.iter().find(|c| c.id == credential.id));
            let key = |c: &adapter_cloud_http::CredentialEntry| (c.method, c.external_id.clone(), c.status, c.image.clone());
            credential.version = match w {
                Some(w) if key(w) == key(credential) => w.version,
                Some(w) => w.version + 1,
                None => 1,
            };
        }
        let flat = |p: &PersonEntry| (p.kind, p.code.clone(), p.name.clone(), p.plate.clone(), p.status, p.valid_from, p.valid_to);
        person.version = match was {
            Some(w) if flat(w) == flat(person) => w.version,
            Some(w) => w.version + 1,
            None => 1,
        };
    }
}

#[derive(PartialEq)]
struct SensorKey(u32, String, u32);
impl SensorKey {
    fn of(s: &adapter_cloud_http::SensorEntry) -> Self {
        Self(s.serial, s.com_port.clone(), s.baud)
    }
}

#[derive(PartialEq)]
struct TerminalKey(String, String, u32, bool, String, String);
impl TerminalKey {
    fn of(t: &TerminalEntry) -> Self {
        Self(t.id.clone(), t.host.clone(), t.port, t.https, t.username.clone(), t.password.clone())
    }
}

#[cfg(test)]
mod more_tests {
    use super::*;

    /// UID hex đổi đúng sang hex, thập phân big-endian và little-endian
    #[test]
    fn card_numbers_follow_the_chosen_format() {
        assert_eq!(card_number("79:7F:3B:E6", CardFormat::Hex).unwrap(), "797F3BE6");
        assert_eq!(card_number("79:7F:3B:E6", CardFormat::DecimalBigEndian).unwrap(), "2038381542");
        assert_eq!(card_number("79-7f-3b-e6", CardFormat::DecimalLittleEndian).unwrap(), "3862658937");
        assert!(card_number("79:7F:3", CardFormat::Hex).is_err());
        assert!(card_number("ZZ", CardFormat::Hex).is_err());
        assert!(CardFormat::parse("xyz").is_err());
    }

    /// chỉ thực thể đã đổi mới tăng version; thực thể mới có version 1
    #[test]
    fn only_changed_entities_get_a_new_version() {
        let mut original = Catalog::default();
        original.people.push(PersonEntry {
            id: 1, kind: PersonKind::Driver, code: "DRV0001".into(), name: "A".into(), plate: None,
            status: PersonStatus::Active, valid_from: None, valid_to: None, version: 3, credentials: vec![],
        });
        let mut same = original.clone();
        bump_versions(&original, &mut same);
        assert_eq!(same.people[0].version, 3);

        let mut changed = original.clone();
        changed.people[0].name = "B".into();
        let mut added = changed.people[0].clone();
        added.id = 2;
        added.code = "DRV0002".into();
        changed.people.push(added);
        bump_versions(&original, &mut changed);
        assert_eq!(changed.people[0].version, 4);
        assert_eq!(changed.people[1].version, 1);
    }
}
