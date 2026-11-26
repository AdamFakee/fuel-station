//! `sync-planner`: Hàm thuần cho việc đồng bộ danh mục xuống máy chấm công: MỘT THAO TÁC CHO MỖI NGƯỜI, so bằng dấu vân tay.
//!
//! # Input
//! - [`TerminalPerson`] (từ `station-core`): trạng thái MONG MUỐN của một người trên máy, đọc từ danh mục cục bộ.
//! - [`TerminalProgress`]: mỗi máy chấm công đã được đẩy dấu vân tay nào cho từng người.
//!
//! # Output
//! - [`person_fingerprint`]: dấu vân tay (băm ổn định) của trạng thái mong muốn của một người.
//! - [`person_steps`]: chuỗi bước (thứ tự cố định) để đưa MỘT người về đúng trạng thái đó trên một máy.
//! - [`plan`]: người nào cần đẩy cho máy nào (dấu vân tay mong muốn khác dấu vân tay đã đẩy, hoặc máy chưa có).
//!
//! # Không làm
//! - Gọi máy chấm công.
//! - Đọc DB.
//! - Giữ trạng thái giữa các lần gọi.
//!
//! # Vì sao một người một thao tác
//! Máy chấm công khóa thẻ theo SỐ THẺ và mặt theo MÃ NHÂN VIÊN, nên các lệnh "thêm" và "xóa" của những bản ghi khác nhau có thể va vào
//! cùng một khóa, và lệnh chạy sau xóa mất kết quả của lệnh chạy trước (thu hồi thẻ rồi cấp lại đúng số thẻ, đổi ảnh mặt...). Thay vì
//! suy từ chênh lệch từng bản ghi, mỗi lần đẩy một người ta ĐẶT LẠI toàn bộ trạng thái của người đó theo một chuỗi cố định
//! (xem [`person_steps`]): không có lệnh xóa nào chạy sau lệnh thêm của cùng khóa.
//!
//! # Thêm một kiểu nhận diện mới (ví dụ vân tay)
//! Chỉ cần ba việc, KHÔNG cần loại dòng đồng bộ mới, luật thứ tự hay luật xóa riêng:
//! 1. thêm trường vào `station_core::TerminalPerson` (và chỗ đọc nó ở adapter lưu trữ);
//! 2. đưa nó vào phần băm ở [`person_fingerprint`] (chỗ có chú thích `THÊM KIỂU NHẬN DIỆN MỚI`);
//! 3. thêm một bước vào [`person_steps`] (chỗ có chú thích `THÊM KIỂU NHẬN DIỆN MỚI`) và một biến thể vào [`PersonStep`].
//!
//! Chi tiết ở `README.md` cùng thư mục.

#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]
// FSM: match phải liệt kê hết các trạng thái và sự kiện, không dùng `_ =>`, để thêm biến thể mới thì trình biên dịch báo chỗ cần sửa.
#![warn(
    clippy::wildcard_enum_match_arm,
    clippy::match_wildcard_for_single_variants
)]

use std::fmt::Write as _;

use station_core::{CredentialId, PartyId, PartyStatus, TerminalId, TerminalPerson, TimeMs};

// ---- dấu vân tay -------------------------------------------------------------------------------

/// Phiên bản của cách chuẩn hóa. Đổi cách chuẩn hóa (hoặc thêm trường vào phần băm) thì tăng số này: mọi dấu vân tay đã đẩy
/// thành "khác" và mọi người được đẩy lại một lần, đúng điều ta muốn sau khi đổi cách băm.
const CANONICAL_VERSION: u8 = 1;

/// Dấu vân tay của trạng thái mong muốn của một người: 16 ký tự hex (FNV-1a 64 bit trên chuỗi chuẩn hóa).
///
/// Hai trạng thái giống nhau cho cùng dấu vân tay; thứ tự các số thẻ không ảnh hưởng. Không dùng để bảo mật, chỉ để phát hiện thay đổi.
///
/// # THÊM KIỂU NHẬN DIỆN MỚI
/// Thêm một trường cho kiểu mới vào nhánh người đang hoạt động của hàm `canonical` (cùng với bước tương ứng ở [`person_steps`]).
#[must_use]
pub fn person_fingerprint(person: &TerminalPerson) -> String {
    format!("{:016x}", fnv1a_64(canonical(person).as_bytes()))
}

/// Chuỗi chuẩn hóa của trạng thái mong muốn. Mỗi trường có nhãn và độ dài để các trường không dính vào nhau.
fn canonical(person: &TerminalPerson) -> String {
    let mut out = String::new();
    let _ = write!(out, "v{CANONICAL_VERSION}");
    field(&mut out, "status", status_text(person.status));
    field(&mut out, "code", &person.code);
    match person.status {
        PartyStatus::Active => {
            field(&mut out, "name", &person.name);
            field(&mut out, "from", &time_text(person.valid_from));
            field(&mut out, "to", &time_text(person.valid_to));

            // THÊM KIỂU NHẬN DIỆN MỚI: đưa nó vào phần băm ở đây (mỗi kiểu một nhãn riêng).
            let mut cards: Vec<&str> = person.cards.iter().map(String::as_str).collect();
            cards.sort_unstable();
            cards.dedup();
            field(&mut out, "cards", &cards.join("\u{1f}"));
            let face = person.face.map_or_else(String::new, |face| {
                format!(
                    "{}/{}/{}",
                    face.credential.0,
                    face.version,
                    face.image_version
                        .map_or_else(|| "-".to_string(), |v| v.to_string())
                )
            });
            field(&mut out, "face", &face);
        }
        // Người không hoạt động chỉ cần xóa khỏi máy: tên, thẻ, mặt không còn quan trọng.
        PartyStatus::Blocked | PartyStatus::Inactive => {}
    }
    out
}

fn field(out: &mut String, label: &str, value: &str) {
    let _ = write!(out, "|{label}={}:{value}", value.len());
}

const fn status_text(status: PartyStatus) -> &'static str {
    match status {
        PartyStatus::Active => "active",
        PartyStatus::Blocked => "blocked",
        PartyStatus::Inactive => "inactive",
    }
}

fn time_text(time: Option<TimeMs>) -> String {
    time.map_or_else(|| "-".to_string(), |t| t.0.to_string())
}

/// FNV-1a 64 bit: đơn giản, ổn định giữa các lần chạy và giữa các phiên bản Rust (khác `DefaultHasher`).
fn fnv1a_64(bytes: &[u8]) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    bytes.iter().fold(OFFSET, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(PRIME)
    })
}

// ---- chuỗi bước cho một người ---------------------------------------------------------------------

/// Một bước trong chuỗi đưa một người về đúng trạng thái trên máy. `employee_no` là `party.code`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersonStep {
    /// Thêm hoặc cập nhật hồ sơ người.
    UpsertPerson {
        /// Mã nhân viên.
        employee_no: String,
        /// Tên hiển thị.
        name: String,
        /// Bắt đầu có hiệu lực.
        valid_from: Option<TimeMs>,
        /// Hết hiệu lực.
        valid_to: Option<TimeMs>,
    },
    /// Xóa người (kèm thẻ và mặt của họ trên máy).
    DeletePerson {
        /// Mã nhân viên.
        employee_no: String,
    },
    /// Xóa HẾT thẻ của người (không xóa người).
    DeleteAllCards {
        /// Mã nhân viên.
        employee_no: String,
    },
    /// Thêm thẻ cho người (số thẻ đã có trên máy thì máy đổi chủ thẻ sang người này).
    UpsertCard {
        /// Mã nhân viên.
        employee_no: String,
        /// Số thẻ.
        card_no: String,
    },
    /// Thêm hoặc thay khuôn mặt của người bằng ảnh của credential này (ảnh do người gọi tìm, planner thuần không giữ ảnh).
    UpsertFace {
        /// Mã nhân viên.
        employee_no: String,
        /// Credential mặt cần lấy ảnh.
        credential: CredentialId,
    },
    /// Xóa khuôn mặt của người.
    DeleteFace {
        /// Mã nhân viên.
        employee_no: String,
    },
}

/// Chuỗi bước đưa MỘT người về đúng trạng thái mong muốn trên một máy. Thao tác nguyên tử về mặt logic: thực hiện đủ theo thứ tự, thất bại
/// giữa chừng thì làm lại từ đầu (mọi bước đều làm lại nhiều lần không hại).
///
/// - Người không hoạt động (cấm, ngưng): chỉ `DeletePerson`.
/// - Người hoạt động: `UpsertPerson`, xóa hết thẻ, thêm từng thẻ đang hoạt động, rồi thêm mặt (có mặt) hoặc xóa mặt (không có mặt).
///
/// Vì sao không bao giờ có lệnh xóa chạy SAU lệnh thêm của cùng khóa: thẻ được dọn sạch TRƯỚC khi thêm lại, và mặt chỉ có MỘT lệnh
/// (thêm hoặc xóa) cho mỗi người. Nên thu hồi rồi cấp lại đúng số thẻ, đổi ảnh, bỏ cấm... đều ra đúng trạng thái.
///
/// # THÊM KIỂU NHẬN DIỆN MỚI
/// Thêm bước của kiểu mới sau bước mặt (và biến thể tương ứng vào [`PersonStep`]); nếu máy giữ nó theo khóa riêng thì bước "xóa hết của
/// người" đặt TRƯỚC các bước thêm, giống thẻ.
#[must_use]
pub fn person_steps(person: &TerminalPerson) -> Vec<PersonStep> {
    let employee_no = person.code.clone();
    match person.status {
        PartyStatus::Blocked | PartyStatus::Inactive => {
            vec![PersonStep::DeletePerson { employee_no }]
        }
        PartyStatus::Active => {
            let mut steps = vec![
                PersonStep::UpsertPerson {
                    employee_no: employee_no.clone(),
                    name: person.name.clone(),
                    valid_from: person.valid_from,
                    valid_to: person.valid_to,
                },
                PersonStep::DeleteAllCards {
                    employee_no: employee_no.clone(),
                },
            ];
            let mut cards: Vec<&String> = person.cards.iter().collect();
            cards.sort_unstable();
            cards.dedup();
            steps.extend(cards.into_iter().map(|card_no| PersonStep::UpsertCard {
                employee_no: employee_no.clone(),
                card_no: card_no.clone(),
            }));
            // THÊM KIỂU NHẬN DIỆN MỚI: thêm bước của nó ở đây.
            steps.push(match person.face {
                Some(face) => PersonStep::UpsertFace {
                    employee_no,
                    credential: face.credential,
                },
                None => PersonStep::DeleteFace { employee_no },
            });
            steps
        }
    }
}

// ---- người nào cần đẩy cho máy nào -------------------------------------------------------------------

/// Trạng thái mong muốn của một người, rút gọn thành dấu vân tay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesiredPerson {
    /// Người nào.
    pub party: PartyId,
    /// Dấu vân tay mong muốn ([`person_fingerprint`]).
    pub fingerprint: String,
}

/// Dấu vân tay đã đẩy thành công cho một người trên một máy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushedPerson {
    /// Người nào.
    pub party: PartyId,
    /// Dấu vân tay đã đẩy.
    pub fingerprint: String,
}

/// Tiến độ của một máy chấm công. Máy mới (hoặc người chưa từng đẩy) thì không có mục tương ứng.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalProgress {
    /// Máy chấm công nào.
    pub terminal: TerminalId,
    /// Những người đã đẩy xuống máy này.
    pub pushed: Vec<PushedPerson>,
}

/// Một người cần đẩy xuống một máy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonPush {
    /// Máy nhận.
    pub terminal: TerminalId,
    /// Người nào.
    pub party: PartyId,
    /// Dấu vân tay mà lần đẩy này đưa máy tới (ghi lại khi thành công).
    pub fingerprint: String,
}

/// Người này có cần đẩy không: dấu vân tay mong muốn khác dấu vân tay đã đẩy, hoặc chưa từng đẩy (`None`).
#[must_use]
pub fn needs_push(desired: &str, pushed: Option<&str>) -> bool {
    pushed != Some(desired)
}

/// Lập kế hoạch: với mỗi máy, những người trong `desired` mà máy chưa có đúng dấu vân tay mong muốn.
///
/// Hàm thuần: cùng đầu vào luôn cho cùng kết quả, giữ thứ tự của `desired` trong mỗi máy, các máy lần lượt theo thứ tự đầu vào.
/// Đẩy xong thì chạy lại ra danh sách rỗng. Máy mới (chưa đẩy gì) nhận TOÀN BỘ `desired`.
#[must_use]
pub fn plan(desired: &[DesiredPerson], terminals: &[TerminalProgress]) -> Vec<PersonPush> {
    let mut pushes = Vec::new();
    for progress in terminals {
        for person in desired {
            let pushed = progress
                .pushed
                .iter()
                .find(|pushed| pushed.party == person.party)
                .map(|pushed| pushed.fingerprint.as_str());
            if needs_push(&person.fingerprint, pushed) {
                pushes.push(PersonPush {
                    terminal: progress.terminal.clone(),
                    party: person.party,
                    fingerprint: person.fingerprint.clone(),
                });
            }
        }
    }
    pushes
}

#[cfg(test)]
mod tests;
