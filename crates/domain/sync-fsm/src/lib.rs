//! `sync-fsm`: Máy trạng thái một chu kỳ đồng bộ danh mục (kéo từ cloud, đẩy xuống máy chấm công) cùng chính sách thử lại.
//!
//! # Input
//! - `Event::Tick(now)`: nhịp đồng hồ (cùng đồng hồ với các mốc thời gian khác).
//! - `Event::Pulled`, `Event::PullFailed { at }`: kết quả bước kéo từ cloud.
//! - `Event::Applied { at }`, `Event::ApplyFailed { at }`: kết quả bước đẩy xuống máy chấm công.
//! - `Event::SyncNow`: người vận hành bảo đồng bộ ngay (cũng là cách gửi lại khi đã `Dead`).
//!
//! # Output
//! - Trạng thái: `Idle`, `Pulling`, `Pushing`, `Synced`, `Failed`, `Dead`.
//! - `Vec<Effect>`: `Pull`, `Push`, `RecordSynced`, `ScheduleRetry`, `GiveUp`.
//!
//! # Không làm
//! - Gọi cloud hay máy chấm công (chỉ ra lệnh `Pull`, `Push` cho vỏ ngoài làm).
//! - Đọc đồng hồ.
//! - Quyết định nội dung lệnh (việc của `sync-planner`) hay giữ dữ liệu đồng bộ (con trỏ `sync_cursor`, bảng `terminal_sync`
//!   là của vỏ ngoài và DB). Máy này chỉ điều phối các bước và chính sách thử lại.
//!
//! # Một chu kỳ
//! ```text
//! Idle/Synced --Tick đến hạn--> Pulling --Pulled--> Pushing --Applied--> Synced (hẹn chu kỳ sau)
//!                                  |                   |
//!                              PullFailed          ApplyFailed
//!                                  v                   v
//!                               Failed(lùi lịch) --Tick đến hạn--> thử lại bước đã hỏng
//!                                  | quá số lần
//!                                  v
//!                                Dead (cảnh báo, chờ SyncNow, không tự bỏ)
//! ```
//! Bước `Push` của vỏ ngoài: đọc các dòng `terminal_sync` còn việc, gọi `sync-planner`, gửi lệnh xuống máy. Không có việc gì thì
//! báo `Applied` ngay, nên luôn đi qua `Push` dù lần kéo không có thay đổi mới (máy chấm công mới thêm vẫn được đẩy).
//!
//! # Cách đọc code này
//! [`transition`] làm hai bước: (1) bỏ qua `Tick` chưa đến hạn; (2) [`transition_table`] là bảng chuyển trạng thái: một `match`
//! phẳng trên `(trạng thái, sự kiện)`, mỗi nhánh là một luật có comment dạng `A --sự kiện--> B`.
//!
//! Chi tiết ở `README.md` cùng thư mục.

#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]
// FSM: match phải liệt kê hết các trạng thái và sự kiện, không dùng `_ =>`, để thêm biến thể mới thì trình biên dịch báo chỗ cần sửa.
#![warn(
    clippy::wildcard_enum_match_arm,
    clippy::match_wildcard_for_single_variants
)]

use station_core::{DurationMs, TimeMs};

/// Chính sách đồng bộ và thử lại.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncPolicy {
    /// Khoảng cách giữa hai chu kỳ đồng bộ thành công.
    pub interval: DurationMs,
    /// Thời gian chờ sau lần lỗi đầu tiên. Mỗi lần lỗi liên tiếp sau đó gấp đôi.
    pub base_backoff: DurationMs,
    /// Thời gian chờ tối đa giữa hai lần thử.
    pub max_backoff: DurationMs,
    /// Số lần lỗi liên tiếp (ở cùng một bước) thì thôi không tự thử nữa, sang `Dead`.
    pub max_attempts: u32,
}

impl Default for SyncPolicy {
    /// Mỗi 60 giây một chu kỳ; lỗi thì chờ 5 giây, gấp đôi mỗi lần, tối đa 5 phút; 8 lần lỗi thì `Dead`.
    fn default() -> Self {
        Self {
            interval: DurationMs::from_secs(60),
            base_backoff: DurationMs::from_secs(5),
            max_backoff: DurationMs::from_secs(300),
            max_attempts: 8,
        }
    }
}

/// Bước của chu kỳ đồng bộ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Kéo thay đổi từ cloud về DB cục bộ.
    Pull,
    /// Đẩy danh mục từ DB cục bộ xuống máy chấm công.
    Push,
}

/// Trạng thái của máy đồng bộ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Mới khởi động, chưa đồng bộ lần nào: lần `Tick` đầu tiên bắt đầu ngay.
    Idle,
    /// Đang chờ kết quả kéo từ cloud.
    Pulling {
        /// Số lần kéo đã lỗi liên tiếp trước lần này (0 là lần đầu của chu kỳ).
        attempt: u32,
    },
    /// Đang chờ kết quả đẩy xuống máy chấm công.
    Pushing {
        /// Số lần đẩy đã lỗi liên tiếp trước lần này (0 là lần đầu của chu kỳ).
        attempt: u32,
    },
    /// Đồng bộ xong, chờ đến chu kỳ sau.
    Synced {
        /// Từ mốc này `Tick` sẽ bắt đầu chu kỳ mới.
        next_pull_at: TimeMs,
    },
    /// Một bước vừa lỗi, đang chờ đến hạn thử lại.
    Failed {
        /// Bước đã lỗi (thử lại đúng bước này).
        stage: Stage,
        /// Số lần lỗi liên tiếp tính cả lần vừa rồi (từ 1).
        attempt: u32,
        /// Từ mốc này `Tick` sẽ thử lại.
        retry_at: TimeMs,
    },
    /// Lỗi quá số lần cho phép: dừng tự thử, đã cảnh báo. Chỉ `SyncNow` mới chạy lại. Không tự bỏ.
    Dead {
        /// Bước đã lỗi cuối cùng.
        stage: Stage,
    },
}

/// Sự kiện đưa vào máy đồng bộ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Nhịp đồng hồ, mang thời điểm hiện tại.
    Tick(TimeMs),
    /// Kéo từ cloud thành công (thay đổi đã áp vào DB cục bộ, con trỏ đã dời).
    Pulled,
    /// Kéo từ cloud lỗi (không có mạng, cloud lỗi, áp giữa chừng lỗi...).
    PullFailed {
        /// Thời điểm lỗi.
        at: TimeMs,
    },
    /// Đẩy xuống máy chấm công thành công (hoặc không còn gì để đẩy).
    Applied {
        /// Thời điểm xong.
        at: TimeMs,
    },
    /// Đẩy xuống máy chấm công lỗi.
    ApplyFailed {
        /// Thời điểm lỗi.
        at: TimeMs,
    },
    /// Người vận hành bảo đồng bộ ngay. Bỏ qua nếu đang kéo hoặc đẩy.
    SyncNow,
}

/// Việc máy đồng bộ nhờ vỏ ngoài làm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Kéo thay đổi từ cloud (từ con trỏ đã lưu), áp vào DB cục bộ trong một giao dịch. Xong thì báo `Pulled` hoặc `PullFailed`.
    Pull,
    /// Lập kế hoạch bằng `sync-planner` và đẩy xuống các máy chấm công. Xong thì báo `Applied` hoặc `ApplyFailed`.
    Push,
    /// Ghi nhận chu kỳ đã đồng bộ xong.
    RecordSynced,
    /// Ghi nhận lần lỗi và giờ thử lại (để ghi log, cập nhật `attempts` và `next_attempt_at`).
    ScheduleRetry {
        /// Bước đã lỗi.
        stage: Stage,
        /// Số lần lỗi liên tiếp tính cả lần vừa rồi.
        attempt: u32,
        /// Giờ thử lại.
        retry_at: TimeMs,
    },
    /// Cảnh báo: quá số lần thử, đã dừng. Cần người vận hành xử lý (`SyncNow`).
    GiveUp {
        /// Bước đã lỗi.
        stage: Stage,
        /// Số lần đã thử.
        attempts: u32,
    },
}

/// Thời gian chờ sau lần lỗi thứ `attempt` (từ 1): `base`, `2*base`, `4*base`..., không vượt `max_backoff`.
#[must_use]
pub fn backoff_delay(policy: &SyncPolicy, attempt: u32) -> DurationMs {
    let doublings = attempt.saturating_sub(1);
    let multiplier = 2u64.saturating_pow(doublings);
    let delay = DurationMs(policy.base_backoff.0.saturating_mul(multiplier));
    delay.min(policy.max_backoff)
}

/// Mốc `Tick` phải đạt tới thì máy mới hành động, nếu trạng thái có mốc như vậy.
const fn deadline(state: &State) -> Option<TimeMs> {
    match state {
        State::Synced { next_pull_at } => Some(*next_pull_at),
        State::Failed { retry_at, .. } => Some(*retry_at),
        State::Idle | State::Pulling { .. } | State::Pushing { .. } | State::Dead { .. } => None,
    }
}

/// Một bước vừa lỗi lần thứ `failed_before + 1`: lùi lịch thử lại, hoặc sang `Dead` nếu đã quá số lần.
fn fail(stage: Stage, failed_before: u32, at: TimeMs, policy: &SyncPolicy) -> (State, Vec<Effect>) {
    let attempt = failed_before.saturating_add(1);
    if attempt >= policy.max_attempts {
        return (
            State::Dead { stage },
            vec![Effect::GiveUp {
                stage,
                attempts: attempt,
            }],
        );
    }
    let retry_at = at.saturating_add(backoff_delay(policy, attempt));
    (
        State::Failed {
            stage,
            attempt,
            retry_at,
        },
        vec![Effect::ScheduleRetry {
            stage,
            attempt,
            retry_at,
        }],
    )
}

/// **Bảng chuyển trạng thái**. Mỗi nhánh là một luật, đọc từ trên xuống là biết hệ thống làm gì.
///
/// Sự kiện không hợp với trạng thái (ví dụ `Applied` đến muộn khi máy đã sang chu kỳ khác) bị bỏ qua, không đổi gì.
/// Không dùng `_ =>`: thêm trạng thái hoặc sự kiện mới thì trình biên dịch chỉ ra nhánh còn thiếu.
fn transition_table(state: State, event: Event, policy: &SyncPolicy) -> (State, Vec<Effect>) {
    match (state, event) {
        // ================= Formula: [Current State] -- Event --> [Next State] + [Effect] =================

        // ----------------- State::Idle -----------------
        // Idle -- Tick --> Pulling + Pull (bắt đầu ngay, không phải chờ)
        (State::Idle, Event::Tick(_)) => (State::Pulling { attempt: 0 }, vec![Effect::Pull]),

        // Idle -- SyncNow --> Pulling + Pull
        (State::Idle, Event::SyncNow) => (State::Pulling { attempt: 0 }, vec![Effect::Pull]),

        // Idle -- kết quả đến muộn --> Idle
        (
            State::Idle,
            Event::Pulled
            | Event::PullFailed { .. }
            | Event::Applied { .. }
            | Event::ApplyFailed { .. },
        ) => (State::Idle, Vec::new()),

        // ----------------- State::Pulling -----------------
        // Pulling -- Pulled --> Pushing + Push
        (State::Pulling { .. }, Event::Pulled) => {
            (State::Pushing { attempt: 0 }, vec![Effect::Push])
        }

        // Pulling -- PullFailed --> Failed(Pull) + ScheduleRetry, hoặc Dead + GiveUp nếu quá số lần
        (State::Pulling { attempt }, Event::PullFailed { at }) => {
            fail(Stage::Pull, attempt, at, policy)
        }

        // Pulling -- Tick, SyncNow, kết quả của bước đẩy --> Pulling (đang chờ cloud, không sinh việc mới)
        (
            State::Pulling { attempt },
            Event::Tick(_) | Event::SyncNow | Event::Applied { .. } | Event::ApplyFailed { .. },
        ) => (State::Pulling { attempt }, Vec::new()),

        // ----------------- State::Pushing -----------------
        // Pushing -- Applied --> Synced + RecordSynced (hẹn chu kỳ sau)
        (State::Pushing { .. }, Event::Applied { at }) => (
            State::Synced {
                next_pull_at: at.saturating_add(policy.interval),
            },
            vec![Effect::RecordSynced],
        ),

        // Pushing -- ApplyFailed --> Failed(Push) + ScheduleRetry, hoặc Dead + GiveUp nếu quá số lần
        (State::Pushing { attempt }, Event::ApplyFailed { at }) => {
            fail(Stage::Push, attempt, at, policy)
        }

        // Pushing -- Tick, SyncNow, kết quả của bước kéo --> Pushing (đang chờ máy chấm công, không sinh việc mới)
        (
            State::Pushing { attempt },
            Event::Tick(_) | Event::SyncNow | Event::Pulled | Event::PullFailed { .. },
        ) => (State::Pushing { attempt }, Vec::new()),

        // ----------------- State::Synced -----------------
        // Synced -- Tick (đã đến hạn) --> Pulling + Pull
        (State::Synced { .. }, Event::Tick(_)) => {
            (State::Pulling { attempt: 0 }, vec![Effect::Pull])
        }

        // Synced -- SyncNow --> Pulling + Pull (không đợi đến chu kỳ sau)
        (State::Synced { .. }, Event::SyncNow) => {
            (State::Pulling { attempt: 0 }, vec![Effect::Pull])
        }

        // Synced -- kết quả đến muộn --> Synced
        (
            State::Synced { next_pull_at },
            Event::Pulled
            | Event::PullFailed { .. }
            | Event::Applied { .. }
            | Event::ApplyFailed { .. },
        ) => (State::Synced { next_pull_at }, Vec::new()),

        // ----------------- State::Failed -----------------
        // Failed(Pull) -- Tick (đã đến hạn) --> Pulling + Pull (giữ số lần lỗi để lùi lịch tiếp)
        (
            State::Failed {
                stage: Stage::Pull,
                attempt,
                ..
            },
            Event::Tick(_),
        ) => (State::Pulling { attempt }, vec![Effect::Pull]),

        // Failed(Push) -- Tick (đã đến hạn) --> Pushing + Push
        (
            State::Failed {
                stage: Stage::Push,
                attempt,
                ..
            },
            Event::Tick(_),
        ) => (State::Pushing { attempt }, vec![Effect::Push]),

        // Failed -- SyncNow --> Pulling + Pull (làm lại từ đầu chu kỳ, bỏ qua giờ hẹn)
        (State::Failed { .. }, Event::SyncNow) => {
            (State::Pulling { attempt: 0 }, vec![Effect::Pull])
        }

        // Failed -- kết quả đến muộn --> Failed
        (
            State::Failed {
                stage,
                attempt,
                retry_at,
            },
            Event::Pulled
            | Event::PullFailed { .. }
            | Event::Applied { .. }
            | Event::ApplyFailed { .. },
        ) => (
            State::Failed {
                stage,
                attempt,
                retry_at,
            },
            Vec::new(),
        ),

        // ----------------- State::Dead -----------------
        // Dead -- SyncNow --> Pulling + Pull (người vận hành gửi lại)
        (State::Dead { .. }, Event::SyncNow) => (State::Pulling { attempt: 0 }, vec![Effect::Pull]),

        // Dead -- Tick, kết quả đến muộn --> Dead (không tự thử lại)
        (
            State::Dead { stage },
            Event::Tick(_)
            | Event::Pulled
            | Event::PullFailed { .. }
            | Event::Applied { .. }
            | Event::ApplyFailed { .. },
        ) => (State::Dead { stage }, Vec::new()),
    }
}

/// Chuyển trạng thái: nhận trạng thái hiện tại, một sự kiện và chính sách; trả về trạng thái mới cùng danh sách Effect.
///
/// Hàm thuần: cùng đầu vào luôn cho cùng đầu ra. Hai bước:
/// 1. `Tick` chưa đến mốc của trạng thái (`Synced`, `Failed`) thì bỏ qua.
/// 2. [`transition_table`].
#[must_use = "Effect phải được thực thi (bỏ quên Pull hoặc Push là đồng bộ đứng im)"]
pub fn transition(state: State, event: Event, policy: &SyncPolicy) -> (State, Vec<Effect>) {
    if let (Event::Tick(now), Some(due)) = (event, deadline(&state)) {
        if now < due {
            return (state, Vec::new());
        }
    }
    transition_table(state, event, policy)
}

/// Máy đồng bộ danh mục (một bản cho cả trạm).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncFsm {
    /// Trạng thái hiện tại.
    state: State,
    /// Chính sách đồng bộ và thử lại.
    policy: SyncPolicy,
}

impl SyncFsm {
    /// Khởi tạo ở `Idle` với chính sách cho trước.
    #[must_use]
    pub const fn new(policy: SyncPolicy) -> Self {
        Self {
            state: State::Idle,
            policy,
        }
    }

    /// Xem trạng thái hiện tại.
    #[must_use]
    pub const fn state(&self) -> &State {
        &self.state
    }

    /// Chính sách đang dùng.
    #[must_use]
    pub const fn policy(&self) -> &SyncPolicy {
        &self.policy
    }

    /// Đưa sự kiện vào máy và nhận danh sách việc cần làm.
    #[must_use = "Effect phải được thực thi (bỏ quên Pull hoặc Push là đồng bộ đứng im)"]
    pub fn handle(&mut self, event: Event) -> Vec<Effect> {
        let (next_state, effects) = transition(self.state, event, &self.policy);
        self.state = next_state;
        effects
    }
}

impl Default for SyncFsm {
    fn default() -> Self {
        Self::new(SyncPolicy::default())
    }
}

#[cfg(test)]
mod tests;
