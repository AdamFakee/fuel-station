//! Unit test của port `TerminalAdmin`: máy chấm công giả giữ danh sách người, thẻ, mặt; lệnh là upsert hoặc xóa theo mã.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use station_core::PortError;

use super::*;

#[derive(Default)]
struct FakeTerminal {
    people: HashMap<String, String>,
    cards: HashMap<String, String>,
    faces: HashSet<String>,
}

/// Quản trị giả: mỗi máy một `FakeTerminal`; máy tên `OFF` không liên lạc được.
#[derive(Default)]
struct FakeTerminalAdmin {
    terminals: Mutex<HashMap<String, FakeTerminal>>,
}

impl TerminalAdmin for FakeTerminalAdmin {
    fn apply(&self, terminal: &TerminalId, command: &TerminalCommand) -> PortResult<()> {
        if terminal.as_str() == "OFF" {
            return Err(PortError::unavailable("máy không liên lạc được"));
        }
        let mut all = self.terminals.lock().unwrap();
        let machine = all.entry(terminal.as_str().to_string()).or_default();
        match command {
            TerminalCommand::UpsertPerson {
                employee_no, name, ..
            } => {
                machine.people.insert(employee_no.clone(), name.clone());
            }
            TerminalCommand::DeletePerson { employee_no } => {
                machine.people.remove(employee_no);
                machine.cards.retain(|_, owner| owner != employee_no);
                machine.faces.remove(employee_no);
            }
            TerminalCommand::UpsertCard {
                employee_no,
                card_no,
            } => {
                if !machine.people.contains_key(employee_no) {
                    return Err(PortError::rejected("phải thêm người trước khi thêm thẻ"));
                }
                machine.cards.insert(card_no.clone(), employee_no.clone());
            }
            TerminalCommand::DeleteCard { card_no } => {
                machine.cards.remove(card_no);
            }
            TerminalCommand::DeleteAllCards { employee_no } => {
                machine.cards.retain(|_, owner| owner != employee_no);
            }
            TerminalCommand::UpsertFace { employee_no, .. } => {
                if !machine.people.contains_key(employee_no) {
                    return Err(PortError::rejected("phải thêm người trước khi thêm mặt"));
                }
                machine.faces.insert(employee_no.clone());
            }
            TerminalCommand::DeleteFace { employee_no } => {
                machine.faces.remove(employee_no);
            }
        }
        Ok(())
    }
}

fn t1() -> TerminalId {
    TerminalId::new("T1")
}

fn upsert_person(code: &str) -> TerminalCommand {
    TerminalCommand::UpsertPerson {
        employee_no: code.to_string(),
        name: "Tuấn".to_string(),
        valid_from: None,
        valid_to: None,
    }
}

/// làm lại cùng một lệnh nhiều lần cho cùng kết quả: thử lại an toàn
#[test]
fn repeating_a_command_gives_the_same_result() {
    let admin = FakeTerminalAdmin::default();
    let port: &dyn TerminalAdmin = &admin;

    port.apply(&t1(), &upsert_person("tuan"))
        .expect("không lỗi");
    port.apply(&t1(), &upsert_person("tuan"))
        .expect("không lỗi");

    let all = admin.terminals.lock().unwrap();
    assert_eq!(all["T1"].people.len(), 1);
}

/// xóa thứ không còn trên máy không phải lỗi
#[test]
fn deleting_something_already_gone_is_not_an_error() {
    let admin = FakeTerminalAdmin::default();

    admin
        .apply(
            &t1(),
            &TerminalCommand::DeleteCard {
                card_no: "0001".to_string(),
            },
        )
        .expect("không lỗi");
    admin
        .apply(
            &t1(),
            &TerminalCommand::DeletePerson {
                employee_no: "khong-co".to_string(),
            },
        )
        .expect("không lỗi");
}

/// thêm thẻ khi chưa có người là bị từ chối (đó là lý do `sync-planner` luôn thêm người trước)
#[test]
fn adding_a_card_before_its_person_is_rejected() {
    let admin = FakeTerminalAdmin::default();
    let card = TerminalCommand::UpsertCard {
        employee_no: "tuan".to_string(),
        card_no: "0001".to_string(),
    };

    let error = admin.apply(&t1(), &card).expect_err("chưa có người");
    assert!(!error.is_retryable(), "thử lại y nguyên vẫn bị từ chối");

    admin
        .apply(&t1(), &upsert_person("tuan"))
        .expect("không lỗi");
    admin.apply(&t1(), &card).expect("không lỗi");
}

/// xóa người thì thẻ và mặt của người đó cũng mất
#[test]
fn deleting_a_person_removes_their_cards_and_face() {
    let admin = FakeTerminalAdmin::default();
    admin
        .apply(&t1(), &upsert_person("tuan"))
        .expect("không lỗi");
    admin
        .apply(
            &t1(),
            &TerminalCommand::UpsertCard {
                employee_no: "tuan".to_string(),
                card_no: "0001".to_string(),
            },
        )
        .expect("không lỗi");
    admin
        .apply(
            &t1(),
            &TerminalCommand::UpsertFace {
                employee_no: "tuan".to_string(),
                image: FaceSource::Url("http://server/face/tuan.jpg".to_string()),
            },
        )
        .expect("không lỗi");

    admin
        .apply(
            &t1(),
            &TerminalCommand::DeletePerson {
                employee_no: "tuan".to_string(),
            },
        )
        .expect("không lỗi");

    let all = admin.terminals.lock().unwrap();
    assert!(
        all["T1"].people.is_empty() && all["T1"].cards.is_empty() && all["T1"].faces.is_empty()
    );
}

/// máy không liên lạc được là lỗi thử lại được
#[test]
fn an_unreachable_terminal_is_a_retryable_error() {
    let admin = FakeTerminalAdmin::default();

    let error = admin
        .apply(&TerminalId::new("OFF"), &upsert_person("tuan"))
        .expect_err("máy tắt");

    assert!(error.is_retryable());
}

/// xóa hết thẻ của một người: thẻ của người khác và chính người đó còn nguyên; người không tồn tại hoặc không có thẻ cũng không phải lỗi
#[test]
fn deleting_all_cards_of_a_person_leaves_the_person_and_other_peoples_cards() {
    let admin = FakeTerminalAdmin::default();
    admin
        .apply(&t1(), &upsert_person("tuan"))
        .expect("không lỗi");
    admin
        .apply(&t1(), &upsert_person("lan"))
        .expect("không lỗi");
    for (employee, card) in [("tuan", "0001"), ("tuan", "0002"), ("lan", "0003")] {
        admin
            .apply(
                &t1(),
                &TerminalCommand::UpsertCard {
                    employee_no: employee.to_string(),
                    card_no: card.to_string(),
                },
            )
            .expect("không lỗi");
    }

    admin
        .apply(
            &t1(),
            &TerminalCommand::DeleteAllCards {
                employee_no: "tuan".to_string(),
            },
        )
        .expect("không lỗi");
    admin
        .apply(
            &t1(),
            &TerminalCommand::DeleteAllCards {
                employee_no: "khong-co".to_string(),
            },
        )
        .expect("người không tồn tại không phải lỗi");

    let all = admin.terminals.lock().unwrap();
    assert_eq!(all["T1"].people.len(), 2, "người vẫn còn");
    assert_eq!(all["T1"].cards.len(), 1);
    assert_eq!(all["T1"].cards["0003"], "lan");
}
