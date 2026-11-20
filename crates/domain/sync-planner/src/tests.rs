//! Unit test của `sync-planner`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

use super::*;

fn person(id: i64) -> Record {
    Record::Person(PartyId(id))
}

fn card(id: i64) -> Record {
    Record::Card(CredentialId(id))
}

fn face(id: i64) -> Record {
    Record::Face(CredentialId(id))
}

fn upsert(record: Record, version: u64) -> CatalogItem {
    CatalogItem {
        record,
        action: Action::Upsert,
        desired_version: version,
    }
}

fn delete(record: Record, version: u64) -> CatalogItem {
    CatalogItem {
        record,
        action: Action::Delete,
        desired_version: version,
    }
}

fn terminal(name: &str, pushed: &[(Record, u64)]) -> TerminalProgress {
    TerminalProgress {
        terminal: TerminalId::new(name),
        pushed: pushed
            .iter()
            .map(|&(record, version)| PushedRecord { record, version })
            .collect(),
    }
}

/// Máy mới, chưa có gì.
fn empty_terminal(name: &str) -> TerminalProgress {
    terminal(name, &[])
}

/// Các (hành động, bản ghi) của kế hoạch, bỏ phần máy và phiên bản để dễ so sánh thứ tự.
fn steps(ops: &[TerminalOp]) -> Vec<(Action, Record)> {
    ops.iter().map(|op| (op.action, op.record)).collect()
}

/// thứ tự thêm
#[test]
fn adds_person_before_card_before_face() {
    // Given: danh mục liệt kê mặt trước, thẻ, rồi người (cố ý ngược)
    let catalog = [upsert(face(3), 1), upsert(card(2), 1), upsert(person(1), 1)];

    // When
    let ops = plan(&catalog, &[empty_terminal("T1")]);

    // Then
    assert_eq!(
        steps(&ops),
        vec![
            (Action::Upsert, person(1)),
            (Action::Upsert, card(2)),
            (Action::Upsert, face(3)),
        ]
    );
}

/// thứ tự xóa ngược lại
#[test]
fn deletes_card_and_face_before_person() {
    // Given: máy đang có người, thẻ, mặt; danh mục liệt kê người trước (cố ý ngược)
    let catalog = [delete(person(1), 2), delete(card(2), 2), delete(face(3), 2)];
    let progress = terminal("T1", &[(person(1), 1), (card(2), 1), (face(3), 1)]);

    // When
    let ops = plan(&catalog, &[progress]);

    // Then
    assert_eq!(
        steps(&ops),
        vec![
            (Action::Delete, face(3)),
            (Action::Delete, card(2)),
            (Action::Delete, person(1)),
        ]
    );
}

/// thêm trước, xóa sau, trong cùng một kế hoạch
#[test]
fn upserts_run_before_deletes_in_the_same_plan() {
    let catalog = [delete(card(9), 2), upsert(person(1), 1)];
    let progress = terminal("T1", &[(card(9), 1)]);

    let ops = plan(&catalog, &[progress]);

    assert_eq!(
        steps(&ops),
        vec![(Action::Upsert, person(1)), (Action::Delete, card(9))]
    );
}

/// đã đẩy đủ version thì bỏ qua
#[test]
fn skips_items_already_pushed_at_desired_version() {
    // Given: người đã đẩy đúng phiên bản 3; thẻ đã đẩy bản 1 nhưng cần bản 2
    let catalog = [upsert(person(1), 3), upsert(card(2), 2)];
    let progress = terminal("T1", &[(person(1), 3), (card(2), 1)]);

    // When
    let ops = plan(&catalog, &[progress]);

    // Then: chỉ thẻ cần đẩy lại, kèm phiên bản mới
    assert_eq!(
        ops,
        vec![TerminalOp {
            terminal: TerminalId::new("T1"),
            action: Action::Upsert,
            record: card(2),
            version: 2,
        }]
    );
}

/// máy có bản mới hơn (hoặc bằng) danh mục thì không đẩy lùi
#[test]
fn never_pushes_an_older_version_over_a_newer_one() {
    let catalog = [upsert(person(1), 2)];
    let progress = terminal("T1", &[(person(1), 5)]);

    assert!(plan(&catalog, &[progress]).is_empty());
}

/// thu hồi thẻ chỉ sinh lệnh xóa thẻ, không xóa người
#[test]
fn revoked_card_yields_only_delete_card() {
    // Given: người vẫn y nguyên (đã đẩy đủ), thẻ vừa bị thu hồi ở phiên bản 2
    let catalog = [upsert(person(1), 1), delete(card(2), 2)];
    let progress = terminal("T1", &[(person(1), 1), (card(2), 1)]);

    // When
    let ops = plan(&catalog, &[progress]);

    // Then
    assert_eq!(steps(&ops), vec![(Action::Delete, card(2))]);
}

/// xóa xong rồi (phiên bản bằng) thì không xóa lại; chưa từng có trên máy thì khỏi xóa
#[test]
fn does_not_delete_what_is_already_gone_or_never_pushed() {
    let catalog = [delete(card(2), 2), delete(card(3), 2)];
    // card(2) đã xóa xong (đẩy phiên bản 2); card(3) máy chưa từng có.
    let progress = terminal("T1", &[(card(2), 2)]);

    assert!(plan(&catalog, &[progress]).is_empty());
}

/// cùng đầu vào cho cùng kế hoạch (idempotent)
#[test]
fn same_input_gives_same_plan() {
    let catalog = [
        upsert(face(3), 1),
        upsert(person(1), 4),
        delete(card(2), 2),
        upsert(card(5), 1),
    ];
    let terminals = [
        terminal("T1", &[(card(2), 1)]),
        terminal("T2", &[(person(1), 1)]),
    ];

    assert_eq!(plan(&catalog, &terminals), plan(&catalog, &terminals));
}

/// đẩy xong thì chạy lại không còn việc
#[test]
fn replanning_after_everything_is_pushed_gives_nothing() {
    let catalog = [upsert(person(1), 4), upsert(card(2), 1)];
    let progress = terminal("T1", &[(person(1), 4), (card(2), 1)]);

    assert!(plan(&catalog, &[progress]).is_empty());
}

/// tài xế và xe không gắn trụ: mỗi bản ghi được đẩy xuống đủ mọi máy chấm công
#[test]
fn every_party_is_planned_for_every_terminal() {
    // Given: một tài xế, một xe; ba máy chấm công đều chưa có gì
    let catalog = [upsert(person(1), 1), upsert(person(2), 1)];
    let terminals = [
        empty_terminal("T1"),
        empty_terminal("T2"),
        empty_terminal("T3"),
    ];

    // When
    let ops = plan(&catalog, &terminals);

    // Then: 2 bản ghi x 3 máy = 6 lệnh, mỗi máy nhận cả hai
    assert_eq!(ops.len(), 6);
    for name in ["T1", "T2", "T3"] {
        let records: Vec<Record> = ops
            .iter()
            .filter(|op| op.terminal.as_str() == name)
            .map(|op| op.record)
            .collect();
        assert_eq!(records, vec![person(1), person(2)], "máy {name}");
    }
}

/// máy chấm công mới thì đẩy TOÀN BỘ danh mục, không chỉ thay đổi mới
#[test]
fn new_terminal_gets_full_catalog() {
    // Given: danh mục cũ, hai máy cũ đã đẩy đủ; máy T3 vừa thêm
    let catalog = [
        upsert(person(1), 1),
        upsert(person(2), 1),
        upsert(card(3), 1),
    ];
    let fully_pushed = [(person(1), 1), (person(2), 1), (card(3), 1)];
    let terminals = [
        terminal("T1", &fully_pushed),
        terminal("T2", &fully_pushed),
        empty_terminal("T3"),
    ];

    // When
    let ops = plan(&catalog, &terminals);

    // Then: máy cũ không có việc; máy mới nhận cả 3 theo đúng thứ tự
    assert!(ops.iter().all(|op| op.terminal.as_str() == "T3"));
    assert_eq!(
        steps(&ops),
        vec![
            (Action::Upsert, person(1)),
            (Action::Upsert, person(2)),
            (Action::Upsert, card(3)),
        ]
    );
}

/// nhiều máy: kế hoạch từng máy đi liền nhau, đúng thứ tự trong mỗi máy
#[test]
fn plans_each_terminal_in_order_one_after_another() {
    let catalog = [upsert(card(2), 1), upsert(person(1), 1)];

    let ops = plan(&catalog, &[empty_terminal("T1"), empty_terminal("T2")]);

    let labels: Vec<(&str, Record)> = ops
        .iter()
        .map(|op| (op.terminal.as_str(), op.record))
        .collect();
    assert_eq!(
        labels,
        vec![
            ("T1", person(1)),
            ("T1", card(2)),
            ("T2", person(1)),
            ("T2", card(2)),
        ]
    );
}

/// không có máy nào hoặc danh mục rỗng thì không có việc
#[test]
fn nothing_to_plan_without_terminals_or_catalog() {
    assert!(plan(&[upsert(person(1), 1)], &[]).is_empty());
    assert!(plan(&[], &[empty_terminal("T1")]).is_empty());
}
