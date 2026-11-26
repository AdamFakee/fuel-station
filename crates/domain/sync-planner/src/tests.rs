//! Unit test của `sync-planner`. Quy ước đầy đủ ở `docs/09-testing.md`.
//!
//! - Tên test là một câu mô tả hành vi, ví dụ `pairs_when_driver_then_vehicle_within_window`.
//! - Bố cục Given / When / Then; mỗi test kiểm một hành vi.
//! - Không `sleep`, không đồng hồ thật: thời gian là tham số.
//! - Trong module test được dùng `use super::*;`, `unwrap()` và `expect()`.

use station_core::TerminalFace;

use super::*;

/// Người hoạt động có hai thẻ và một mặt.
fn active_person() -> TerminalPerson {
    TerminalPerson {
        id: PartyId(1001),
        code: "DRV0001".to_string(),
        name: "Tuấn".to_string(),
        status: PartyStatus::Active,
        valid_from: None,
        valid_to: None,
        cards: vec!["CARD-B".to_string(), "CARD-A".to_string()],
        face: Some(TerminalFace {
            credential: CredentialId(30_001),
            version: 1,
            image_version: Some(1),
        }),
    }
}

fn with_status(status: PartyStatus) -> TerminalPerson {
    TerminalPerson {
        status,
        ..active_person()
    }
}

fn desired(party: i64, fingerprint: &str) -> DesiredPerson {
    DesiredPerson {
        party: PartyId(party),
        fingerprint: fingerprint.to_string(),
    }
}

fn terminal(name: &str, pushed: &[(i64, &str)]) -> TerminalProgress {
    TerminalProgress {
        terminal: TerminalId::new(name),
        pushed: pushed
            .iter()
            .map(|&(party, fingerprint)| PushedPerson {
                party: PartyId(party),
                fingerprint: fingerprint.to_string(),
            })
            .collect(),
    }
}

// ---- chuỗi bước cho một người --------------------------------------------------------------------

/// người hoạt động: đặt lại toàn bộ trạng thái theo đúng thứ tự: người, xóa hết thẻ, thêm từng thẻ, rồi mặt
#[test]
fn an_active_person_is_reset_in_a_fixed_order_person_cards_face() {
    let steps = person_steps(&active_person());

    let employee_no = "DRV0001".to_string();
    assert_eq!(
        steps,
        vec![
            PersonStep::UpsertPerson {
                employee_no: employee_no.clone(),
                name: "Tuấn".to_string(),
                valid_from: None,
                valid_to: None,
            },
            PersonStep::DeleteAllCards {
                employee_no: employee_no.clone()
            },
            PersonStep::UpsertCard {
                employee_no: employee_no.clone(),
                card_no: "CARD-A".to_string()
            },
            PersonStep::UpsertCard {
                employee_no: employee_no.clone(),
                card_no: "CARD-B".to_string()
            },
            PersonStep::UpsertFace {
                employee_no,
                credential: CredentialId(30_001)
            },
        ]
    );
}

/// người bị cấm hoặc ngưng: chỉ xóa người (máy xóa kèm thẻ và mặt)
#[test]
fn a_blocked_or_inactive_person_is_only_deleted() {
    for status in [PartyStatus::Blocked, PartyStatus::Inactive] {
        assert_eq!(
            person_steps(&with_status(status)),
            vec![PersonStep::DeletePerson {
                employee_no: "DRV0001".to_string()
            }],
            "{status:?}"
        );
    }
}

/// không có mặt đang hoạt động: xóa mặt (gỡ ảnh trên admin); có mặt thì chỉ thêm, không bao giờ xóa
#[test]
fn a_person_without_a_face_gets_delete_face_and_with_one_never_does() {
    let without = TerminalPerson {
        face: None,
        ..active_person()
    };

    let delete_faces = |p: &TerminalPerson| {
        person_steps(p)
            .iter()
            .filter(|s| matches!(s, PersonStep::DeleteFace { .. }))
            .count()
    };

    assert_eq!(delete_faces(&without), 1);
    assert_eq!(delete_faces(&active_person()), 0, "đổi ảnh không xóa mặt");
}

/// không có thẻ nào: vẫn xóa hết thẻ cũ (thẻ vừa thu hồi phải biến mất khỏi máy), và không thêm thẻ
#[test]
fn a_person_without_cards_still_clears_the_cards_on_the_terminal() {
    let person = TerminalPerson {
        cards: Vec::new(),
        ..active_person()
    };

    let steps = person_steps(&person);

    assert!(steps.contains(&PersonStep::DeleteAllCards {
        employee_no: "DRV0001".to_string()
    }));
    assert!(
        !steps
            .iter()
            .any(|s| matches!(s, PersonStep::UpsertCard { .. }))
    );
}

/// luật ở gốc của lỗi thu hồi rồi cấp lại cùng số thẻ: không có lệnh xóa nào đứng SAU lệnh thêm
#[test]
fn no_delete_step_ever_comes_after_an_upsert_step_that_could_share_its_key() {
    for person in [
        active_person(),
        TerminalPerson {
            face: None,
            ..active_person()
        },
        TerminalPerson {
            cards: Vec::new(),
            ..active_person()
        },
    ] {
        let steps = person_steps(&person);

        // Xóa thẻ (DeleteAllCards) phải đứng trước mọi UpsertCard.
        let clear = steps
            .iter()
            .position(|s| matches!(s, PersonStep::DeleteAllCards { .. }))
            .expect("có bước xóa hết thẻ");
        let first_card = steps
            .iter()
            .position(|s| matches!(s, PersonStep::UpsertCard { .. }));
        if let Some(first_card) = first_card {
            assert!(clear < first_card, "{steps:?}");
        }
        // Mặt chỉ có đúng một bước (thêm hoặc xóa), và nó là bước cuối.
        let faces = steps
            .iter()
            .filter(|s| {
                matches!(
                    s,
                    PersonStep::UpsertFace { .. } | PersonStep::DeleteFace { .. }
                )
            })
            .count();
        assert_eq!(faces, 1, "{steps:?}");
        assert!(matches!(
            steps.last(),
            Some(PersonStep::UpsertFace { .. } | PersonStep::DeleteFace { .. })
        ));
    }
}

/// hiệu lực đi theo hồ sơ người
#[test]
fn validity_is_carried_in_the_person_step() {
    let person = TerminalPerson {
        valid_from: Some(TimeMs(1_000)),
        valid_to: Some(TimeMs(9_000)),
        ..active_person()
    };

    assert_eq!(
        person_steps(&person).first(),
        Some(&PersonStep::UpsertPerson {
            employee_no: "DRV0001".to_string(),
            name: "Tuấn".to_string(),
            valid_from: Some(TimeMs(1_000)),
            valid_to: Some(TimeMs(9_000)),
        })
    );
}

/// số thẻ trùng chỉ thêm một lần
#[test]
fn duplicate_card_numbers_are_added_once() {
    let person = TerminalPerson {
        cards: vec!["X".to_string(), "X".to_string()],
        ..active_person()
    };

    let adds = person_steps(&person)
        .iter()
        .filter(|s| matches!(s, PersonStep::UpsertCard { .. }))
        .count();

    assert_eq!(adds, 1);
}

// ---- dấu vân tay ----------------------------------------------------------------------------------

/// cùng trạng thái thì cùng dấu vân tay, và dấu vân tay ổn định giữa các lần chạy (giá trị cố định, không phụ thuộc phiên bản Rust)
#[test]
fn the_fingerprint_is_stable_and_has_sixteen_hex_digits() {
    let first = person_fingerprint(&active_person());

    assert_eq!(first, person_fingerprint(&active_person()));
    assert_eq!(first.len(), 16);
    assert!(first.chars().all(|c| c.is_ascii_hexdigit()));
    // Giá trị cố định: đổi nó nghĩa là đổi cách chuẩn hóa và mọi người sẽ bị đẩy lại (xem CANONICAL_VERSION).
    assert_eq!(
        fnv1a_64(b"a"),
        0xaf63_dc4c_8601_ec8c,
        "vector thử của FNV-1a"
    );
}

/// thứ tự thẻ không đổi dấu vân tay
#[test]
fn the_card_order_does_not_change_the_fingerprint() {
    let reversed = TerminalPerson {
        cards: vec!["CARD-A".to_string(), "CARD-B".to_string()],
        ..active_person()
    };

    assert_eq!(
        person_fingerprint(&active_person()),
        person_fingerprint(&reversed)
    );
}

/// mỗi thứ máy cần biết mà đổi thì dấu vân tay đổi
#[test]
fn every_field_the_terminal_cares_about_changes_the_fingerprint() {
    let base = person_fingerprint(&active_person());
    let changes: Vec<(&str, TerminalPerson)> = vec![
        (
            "tên",
            TerminalPerson {
                name: "Khác".to_string(),
                ..active_person()
            },
        ),
        (
            "mã nhân viên",
            TerminalPerson {
                code: "DRV9".to_string(),
                ..active_person()
            },
        ),
        (
            "hiệu lực từ",
            TerminalPerson {
                valid_from: Some(TimeMs(1)),
                ..active_person()
            },
        ),
        (
            "hiệu lực đến",
            TerminalPerson {
                valid_to: Some(TimeMs(1)),
                ..active_person()
            },
        ),
        (
            "thêm thẻ",
            TerminalPerson {
                cards: vec!["CARD-A".into(), "CARD-B".into(), "CARD-C".into()],
                ..active_person()
            },
        ),
        (
            "bớt thẻ",
            TerminalPerson {
                cards: vec!["CARD-A".into()],
                ..active_person()
            },
        ),
        (
            "đổi số thẻ",
            TerminalPerson {
                cards: vec!["CARD-A".into(), "CARD-Z".into()],
                ..active_person()
            },
        ),
        (
            "gỡ mặt",
            TerminalPerson {
                face: None,
                ..active_person()
            },
        ),
        (
            "mặt mới",
            TerminalPerson {
                face: Some(TerminalFace {
                    credential: CredentialId(30_002),
                    version: 1,
                    image_version: Some(1),
                }),
                ..active_person()
            },
        ),
        (
            "ảnh mới cho cùng mặt",
            TerminalPerson {
                face: Some(TerminalFace {
                    credential: CredentialId(30_001),
                    version: 1,
                    image_version: Some(2),
                }),
                ..active_person()
            },
        ),
        (
            "mặt đổi phiên bản",
            TerminalPerson {
                face: Some(TerminalFace {
                    credential: CredentialId(30_001),
                    version: 2,
                    image_version: Some(1),
                }),
                ..active_person()
            },
        ),
        ("bị cấm", with_status(PartyStatus::Blocked)),
        ("ngưng", with_status(PartyStatus::Inactive)),
    ];

    for (what, person) in changes {
        assert_ne!(
            person_fingerprint(&person),
            base,
            "đổi {what} phải đổi dấu vân tay"
        );
    }
}

/// bỏ cấm: dấu vân tay quay về trạng thái hoạt động khác với lúc bị cấm, nên người được đẩy lại đầy đủ
#[test]
fn blocking_then_unblocking_gives_back_the_active_fingerprint() {
    let blocked = person_fingerprint(&with_status(PartyStatus::Blocked));
    let active = person_fingerprint(&active_person());

    assert_ne!(blocked, active);
    assert_eq!(
        active,
        person_fingerprint(&with_status(PartyStatus::Active))
    );
}

/// người không hoạt động: tên, thẻ, mặt không còn quan trọng (chỉ xóa khỏi máy), nên đổi chúng không đổi dấu vân tay
#[test]
fn only_status_and_code_matter_for_a_person_who_is_not_active() {
    let blocked = with_status(PartyStatus::Blocked);
    let blocked_other_details = TerminalPerson {
        name: "Tên khác".to_string(),
        cards: Vec::new(),
        face: None,
        ..blocked.clone()
    };

    assert_eq!(
        person_fingerprint(&blocked),
        person_fingerprint(&blocked_other_details)
    );
}

/// các trường không dính vào nhau: ("ab", "c") khác ("a", "bc")
#[test]
fn fields_cannot_be_confused_by_moving_characters_between_them() {
    let one = TerminalPerson {
        code: "ab".to_string(),
        name: "c".to_string(),
        ..active_person()
    };
    let two = TerminalPerson {
        code: "a".to_string(),
        name: "bc".to_string(),
        ..active_person()
    };

    assert_ne!(person_fingerprint(&one), person_fingerprint(&two));
}

// ---- người nào cần đẩy cho máy nào ----------------------------------------------------------------------

/// máy mới chưa có gì nhận TOÀN BỘ người
#[test]
fn a_new_terminal_gets_every_person() {
    let pushes = plan(&[desired(1, "a"), desired(2, "b")], &[terminal("T1", &[])]);

    let parties: Vec<i64> = pushes.iter().map(|p| p.party.0).collect();
    assert_eq!(parties, vec![1, 2]);
    assert!(pushes.iter().all(|p| p.terminal == TerminalId::new("T1")));
}

/// dấu vân tay đã đẩy bằng dấu vân tay mong muốn thì bỏ qua; khác thì đẩy
#[test]
fn a_person_is_pushed_only_when_the_fingerprint_differs() {
    let pushes = plan(
        &[desired(1, "a"), desired(2, "b"), desired(3, "c")],
        &[terminal("T1", &[(1, "a"), (2, "OLD")])],
    );

    let parties: Vec<i64> = pushes.iter().map(|p| p.party.0).collect();
    assert_eq!(parties, vec![2, 3], "1 đã đủ; 2 đổi; 3 chưa có");
    assert_eq!(pushes.first().map(|p| p.fingerprint.as_str()), Some("b"));
}

/// đẩy xong rồi lập kế hoạch lại thì rỗng
#[test]
fn replanning_after_everything_is_pushed_gives_nothing() {
    let people = [desired(1, "a"), desired(2, "b")];

    let pushes = plan(&people, &[terminal("T1", &[(1, "a"), (2, "b")])]);

    assert!(pushes.is_empty());
}

/// mỗi máy được xét riêng: máy này đủ, máy kia thiếu thì chỉ máy kia nhận
#[test]
fn each_terminal_is_judged_on_its_own_progress() {
    let pushes = plan(
        &[desired(1, "a")],
        &[terminal("T1", &[(1, "a")]), terminal("T2", &[])],
    );

    assert_eq!(pushes.len(), 1);
    assert_eq!(
        pushes.first().map(|p| p.terminal.clone()),
        Some(TerminalId::new("T2"))
    );
}

/// các máy đi lần lượt, mỗi máy giữ thứ tự của danh sách người
#[test]
fn terminals_are_planned_one_after_another_in_input_order() {
    let pushes = plan(
        &[desired(1, "a"), desired(2, "b")],
        &[terminal("T1", &[]), terminal("T2", &[])],
    );

    let order: Vec<(String, i64)> = pushes
        .iter()
        .map(|p| (p.terminal.as_str().to_string(), p.party.0))
        .collect();
    assert_eq!(
        order,
        vec![
            ("T1".to_string(), 1),
            ("T1".to_string(), 2),
            ("T2".to_string(), 1),
            ("T2".to_string(), 2)
        ]
    );
}

/// cùng đầu vào cho cùng kế hoạch
#[test]
fn same_input_gives_same_plan() {
    let people = [desired(1, "a"), desired(2, "b")];
    let terminals = [terminal("T1", &[(1, "x")]), terminal("T2", &[])];

    assert_eq!(plan(&people, &terminals), plan(&people, &terminals));
}

/// không có gì để lập kế hoạch
#[test]
fn nothing_to_plan_without_terminals_or_people() {
    assert!(plan(&[], &[terminal("T1", &[])]).is_empty());
    assert!(plan(&[desired(1, "a")], &[]).is_empty());
}

/// chưa từng đẩy (`None`) luôn cần đẩy, kể cả khi dấu vân tay mong muốn là chuỗi rỗng
#[test]
fn never_pushed_always_needs_a_push() {
    assert!(needs_push("a", None));
    assert!(needs_push("", None));
    assert!(needs_push("a", Some("b")));
    assert!(!needs_push("a", Some("a")));
}
