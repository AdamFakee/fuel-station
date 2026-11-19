//! BÀI 10 — State machine (FSM) từng bước
//!
//! Chạy:  cargo run -p lessons --example l10_fsm
//!
//! FSM = máy trạng thái hữu hạn: tại mỗi thời điểm hệ thống ở ĐÚNG MỘT trạng thái; một SỰ KIỆN
//! làm nó chuyển sang trạng thái khác và (có thể) sinh ra HÀNH ĐỘNG.
//!
//! Bản cho dự án sẽ nằm ở `crates/domain/pump-fsm` (bạn tự viết). Bài này đi từng bước để hiểu vì sao nó thiết kế vậy.

// ---------------------------------------------------------------------------
// BƯỚC 1: cách làm dễ sai, dùng nhiều cờ bool
// ---------------------------------------------------------------------------

#[allow(dead_code)]
struct BadPump {
    enabled: bool,
    pumping: bool,
    done: bool,
}

// 3 cờ bool = 8 tổ hợp, nhưng chỉ vài tổ hợp có nghĩa. Kiểu dữ liệu không ngăn được tổ hợp vô nghĩa
// như "chưa mở khoá nhưng đang bơm và đã xong". Bug kiểu này rất khó tìm.

// ---------------------------------------------------------------------------
// BƯỚC 2-3: dùng enum cho trạng thái, enum cho sự kiện, hàm chuyển trạng thái
// ---------------------------------------------------------------------------

/// Mỗi trạng thái mang theo ĐÚNG dữ liệu nó cần. `Done` không thể tồn tại mà thiếu `ml`.
#[derive(Debug, Clone, PartialEq)]
enum State {
    Locked,
    Ready { limit_ml: u32 },
    Pumping { limit_ml: u32, ml: u32 },
    Done { ml: u32 },
}

#[derive(Debug, Clone, Copy)]
enum Event {
    Authorize { limit_ml: u32 },
    Flow { ml: u32 },
    TriggerReleased,
    Lock,
}

// ---------------------------------------------------------------------------
// BƯỚC 4: tách "hành động" (tác dụng phụ) ra khỏi "logic chuyển trạng thái"
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
enum Action {
    OpenValve,
    CloseValve,
    SaveTransaction { ml: u32 },
}

/// Hàm THUẦN: cùng đầu vào luôn cho cùng đầu ra, không đụng phần cứng, không in ra.
/// Nhờ vậy test cực dễ. Việc thực hiện `Action` (gửi lệnh thật) do code bên ngoài làm.
fn step(state: State, event: Event) -> (State, Vec<Action>) {
    match (state, event) {
        (State::Locked, Event::Authorize { limit_ml }) => {
            (State::Ready { limit_ml }, vec![Action::OpenValve])
        }
        (State::Ready { limit_ml }, Event::Flow { ml }) if ml > 0 => {
            (State::Pumping { limit_ml, ml }, vec![])
        }
        (
            State::Pumping {
                limit_ml,
                ml: so_far,
            },
            Event::Flow { ml },
        ) => {
            let total = so_far + ml;
            if total >= limit_ml {
                // Đủ giới hạn: tự đóng van và lưu giao dịch.
                (
                    State::Done { ml: limit_ml },
                    vec![Action::CloseValve, Action::SaveTransaction { ml: limit_ml }],
                )
            } else {
                (
                    State::Pumping {
                        limit_ml,
                        ml: total,
                    },
                    vec![],
                )
            }
        }
        (State::Pumping { ml, .. }, Event::TriggerReleased) => (
            State::Done { ml },
            vec![Action::CloseValve, Action::SaveTransaction { ml }],
        ),
        (State::Ready { .. }, Event::Lock) => (State::Locked, vec![Action::CloseValve]),
        (State::Done { .. }, Event::Lock) => (State::Locked, vec![]),

        // BƯỚC 5: sự kiện không hợp lệ ở trạng thái hiện tại thì bỏ qua, giữ nguyên trạng thái.
        // (Có thể chọn cách khác: trả Err, hoặc ghi log cảnh báo. Quyết định theo hệ thống.)
        (state, _) => (state, vec![]),
    }
}

fn main() {
    let events = [
        Event::Flow { ml: 100 }, // bị bỏ qua vì chưa mở khoá
        Event::Authorize { limit_ml: 2_000 },
        Event::Flow { ml: 500 },
        Event::Flow { ml: 500 },
        Event::TriggerReleased, // tài xế nhả cò sớm
        Event::Lock,
    ];

    let mut state = State::Locked;
    let mut saved = Vec::new();

    println!("-------");

    for event in events {
        // `step` nhận state theo giá trị (move) rồi trả state mới, nên gán lại.
        let (next, actions) = step(state, event);
        state = next;
        println!("event: {event:?} -> state: {state:?}  actions: {actions:?}");

        for action in actions {
            if let Action::SaveTransaction { ml } = action {
                saved.push(ml);
            }
        }
    }

    println!("--------");

    // Kiểm tra bằng assert: nếu sai, chương trình dừng và báo lỗi.
    assert_eq!(state, State::Locked);
    assert_eq!(saved, vec![1_000]);

    // Kịch bản đủ giới hạn thì FSM tự dừng.
    let (s, _) = step(
        State::Pumping {
            limit_ml: 1_000,
            ml: 900,
        },
        Event::Flow { ml: 300 },
    );
    assert_eq!(s, State::Done { ml: 1_000 });
    println!("OK: FSM hoạt động đúng");

    // NHỚ:
    //  - Trạng thái là enum, dữ liệu gắn theo trạng thái.
    //  - `match (state, event)` liệt kê MỌI cặp có nghĩa; cặp còn lại rơi vào nhánh `_`.
    //  - Logic thuần trả về hành động; code ngoài mới thực hiện tác dụng phụ.
    //  - Muốn test: gọi `step` với dãy sự kiện và so sánh kết quả.
    //
    // SO SÁNH: trong ProMedi bạn dùng XState (TypeScript). Ý tưởng giống hệt: state, event,
    // transition, action. Khác ở chỗ Rust kiểm tra tính đầy đủ bằng trình biên dịch.

    // BÀI TẬP:
    // 1. Thêm `Event::Cancel` ở `Pumping` -> `Done` với lượng đã bơm, đóng van và lưu.
    // 2. Thêm trạng thái `Faulted` khi gặp `Event::DeviceLost`.
    // 3. Áp dụng vào `crates/domain/pump-fsm`: danh sách test cần viết ở `src/tests.rs` của crate đó.
}
