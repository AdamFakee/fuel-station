//! Unit test của port Directory: dùng bản giả trong bộ nhớ để kiểm hợp đồng ba kết quả.
use std::collections::HashMap;

use station_core::{
    CredentialId, CredentialStatus, Method, PartyId, PartyKind, PartyStatus, Person, PortError,
};

use super::*;

/// Cài đặt tối giản trong bộ nhớ, để thấy một adapter chỉ cần đáp ứng trait.
/// `Err` nếu `broken`, mô phỏng DB hỏng.
struct FakeDirectory {
    entries: HashMap<Credential, Resolved>,
    broken: bool,
}

impl Directory for FakeDirectory {
    fn resolve(&self, credential: &Credential) -> PortResult<Option<Resolved>> {
        if self.broken {
            return Err(PortError::unavailable("DB không đọc được"));
        }
        Ok(self.entries.get(credential).cloned())
    }
}

fn card(id: &str) -> Credential {
    Credential {
        method: Method::Card,
        external_id: id.to_string(),
    }
}

fn driver_resolved() -> Resolved {
    Resolved {
        person: Person {
            id: PartyId(7),
            kind: PartyKind::Driver,
            code: "tuan".to_string(),
            name: "Tuấn".to_string(),
            status: PartyStatus::Active,
            valid_from: None,
            valid_to: None,
            allowed_here: true,
        },
        credential_id: CredentialId(70),
        method: Method::Card,
        credential_status: CredentialStatus::Active,
    }
}

fn directory(broken: bool) -> FakeDirectory {
    FakeDirectory {
        entries: HashMap::from([(card("0001"), driver_resolved())]),
        broken,
    }
}

/// Dùng qua `&dyn Directory`: nơi gọi không biết đằng sau là gì.
fn lookup(directory: &dyn Directory, credential: &Credential) -> PortResult<Option<Resolved>> {
    directory.resolve(credential)
}

/// tìm thấy
#[test]
fn resolves_known_credential() {
    let dir = directory(false);

    let found = lookup(&dir, &card("0001")).expect("không lỗi");

    assert_eq!(found, Some(driver_resolved()));
}

/// không có là câu trả lời bình thường, không phải lỗi
#[test]
fn unknown_credential_is_ok_none_not_an_error() {
    let dir = directory(false);

    let found = lookup(&dir, &card("9999")).expect("không lỗi");

    assert_eq!(found, None);
}

/// không đọc được thì là lỗi, và lỗi mang loại để lõi biết thử lại được
#[test]
fn unreadable_data_is_an_error_that_can_be_retried() {
    let dir = directory(true);

    let error = lookup(&dir, &card("0001")).expect_err("đáng lẽ lỗi");

    assert!(error.is_retryable());
}
