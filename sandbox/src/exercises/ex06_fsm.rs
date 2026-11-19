//! BÀI TẬP 6: state machine (ôn bài l10)
//!
//! Kiểu dữ liệu đã cho sẵn. Việc của bạn là viết `step`, giống `step` trong bài l10 NHƯNG có thêm
//! sự kiện `Cancel` (tài xế hoặc hệ thống huỷ lượt đổ):
//!
//! | Trạng thái | Sự kiện | Kết quả |
//! |---|---|---|
//! | Locked   | Authorize{limit_ml}   | Ready{limit_ml}, [OpenValve] |
//! | Ready    | Flow{ml} với ml > 0   | Pumping{limit_ml, ml}, [] |
//! | Pumping  | Flow{ml}              | cộng dồn; nếu tổng >= limit thì Done{ml: limit}, [CloseValve, SaveTransaction{ml: limit}] |
//! | Pumping  | TriggerReleased       | Done{ml}, [CloseValve, SaveTransaction{ml}] |
//! | Pumping  | Cancel                | Done{ml đã bơm}, [CloseValve, SaveTransaction{ml đã bơm}] |
//! | Ready    | Cancel                | Locked, [CloseValve] |
//! | Ready    | Lock                  | Locked, [CloseValve] |
//! | Done     | Lock                  | Locked, [] |
//! | còn lại  | bất kỳ                | giữ nguyên trạng thái, [] |
//!
//! Chạy:  cargo test -p sandbox ex06
//! Đáp án tham khảo: sandbox/solutions/ex06_fsm.rs.txt

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    Locked,
    Ready { limit_ml: u32 },
    Pumping { limit_ml: u32, ml: u32 },
    Done { ml: u32 },
}

#[derive(Debug, Clone, Copy)]
pub enum Event {
    Authorize { limit_ml: u32 },
    Flow { ml: u32 },
    TriggerReleased,
    Cancel,
    Lock,
}

#[derive(Debug, PartialEq)]
pub enum Action {
    OpenValve,
    CloseValve,
    SaveTransaction { ml: u32 },
}

pub fn step(state: State, event: Event) -> (State, Vec<Action>) {
    todo!(
        "gợi ý: match trên tuple (state, event), nhánh cuối (state, _) => (state, vec![]) để bỏ qua phần còn lại"
    )
}

// ================= TEST (đừng sửa phần dưới) =================
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn authorize_opens_valve() {
        let (s, a) = step(State::Locked, Event::Authorize { limit_ml: 2_000 });
        assert_eq!(s, State::Ready { limit_ml: 2_000 });
        assert_eq!(a, vec![Action::OpenValve]);
    }

    #[test]
    fn first_flow_starts_pumping() {
        let (s, a) = step(State::Ready { limit_ml: 2_000 }, Event::Flow { ml: 100 });
        assert_eq!(
            s,
            State::Pumping {
                limit_ml: 2_000,
                ml: 100
            }
        );
        assert!(a.is_empty());

        // Dòng chảy bằng 0 chưa tính là bắt đầu bơm.
        let (s, _) = step(State::Ready { limit_ml: 2_000 }, Event::Flow { ml: 0 });
        assert_eq!(s, State::Ready { limit_ml: 2_000 });
    }

    #[test]
    fn flow_accumulates_then_stops_at_limit() {
        let (s, a) = step(
            State::Pumping {
                limit_ml: 1_000,
                ml: 400,
            },
            Event::Flow { ml: 100 },
        );
        assert_eq!(
            s,
            State::Pumping {
                limit_ml: 1_000,
                ml: 500
            }
        );
        assert!(a.is_empty());

        let (s, a) = step(
            State::Pumping {
                limit_ml: 1_000,
                ml: 900,
            },
            Event::Flow { ml: 300 },
        );
        assert_eq!(s, State::Done { ml: 1_000 });
        assert_eq!(
            a,
            vec![Action::CloseValve, Action::SaveTransaction { ml: 1_000 }]
        );
    }

    #[test]
    fn trigger_released_saves_what_was_pumped() {
        let (s, a) = step(
            State::Pumping {
                limit_ml: 5_000,
                ml: 1_200,
            },
            Event::TriggerReleased,
        );
        assert_eq!(s, State::Done { ml: 1_200 });
        assert_eq!(
            a,
            vec![Action::CloseValve, Action::SaveTransaction { ml: 1_200 }]
        );
    }

    #[test]
    fn cancel_while_pumping_saves_what_was_pumped() {
        let (s, a) = step(
            State::Pumping {
                limit_ml: 2_000,
                ml: 700,
            },
            Event::Cancel,
        );
        assert_eq!(s, State::Done { ml: 700 });
        assert_eq!(
            a,
            vec![Action::CloseValve, Action::SaveTransaction { ml: 700 }]
        );
    }

    #[test]
    fn cancel_or_lock_while_ready_locks() {
        let ready = || State::Ready { limit_ml: 1_000 };
        assert_eq!(
            step(ready(), Event::Cancel),
            (State::Locked, vec![Action::CloseValve])
        );
        assert_eq!(
            step(ready(), Event::Lock),
            (State::Locked, vec![Action::CloseValve])
        );
    }

    #[test]
    fn lock_after_done() {
        assert_eq!(
            step(State::Done { ml: 10 }, Event::Lock),
            (State::Locked, vec![])
        );
    }

    #[test]
    fn irrelevant_events_are_ignored() {
        assert_eq!(
            step(State::Locked, Event::Flow { ml: 100 }),
            (State::Locked, vec![])
        );
        assert_eq!(step(State::Locked, Event::Cancel), (State::Locked, vec![]));
        assert_eq!(
            step(State::Done { ml: 10 }, Event::Flow { ml: 5 }),
            (State::Done { ml: 10 }, vec![])
        );
    }
}
