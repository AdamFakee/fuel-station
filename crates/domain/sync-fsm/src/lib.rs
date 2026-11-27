//! `sync-fsm`: Lịch KÉO danh mục từ cloud: mỗi chu kỳ một lần, lỗi thì thử lại thưa dần và không bao giờ bỏ.
//!
//! Việc đẩy xuống máy chấm công KHÔNG nằm ở máy này: nó tính riêng cho từng máy (xem `edge-service::sync_task`), để một máy chấm công
//! lỗi không làm trạm ngừng kéo danh mục.
//!
//! # Input
//! - `Event::Tick(now)`: nhịp đồng hồ (cùng đồng hồ với các mốc thời gian khác).
//! - `Event::Pulled { at }`, `Event::PullFailed { at }`: kết quả kéo từ cloud.
//! - `Event::SyncNow`: người vận hành bảo đồng bộ ngay.
//!
//! # Output
//! - Trạng thái: `Idle`, `Pulling`, `Synced`, `Failed`.
//! - `Vec<Effect>`: `Pull`, `RecordSynced`, `ScheduleRetry`.
//!
//! # Không làm
//! - Gọi cloud (chỉ ra lệnh `Pull` cho vỏ ngoài làm).
//! - Đọc đồng hồ.
//! - Đẩy xuống máy chấm công, hay giữ dữ liệu đồng bộ (con trỏ `sync_cursor`, bảng `terminal_sync` là của vỏ ngoài và DB).
//!
//! # Một chu kỳ
//! ```text
//! Idle/Synced --Tick đến hạn--> Pulling --Pulled--> Synced (hẹn chu kỳ sau)
//!                                  |
//!                              PullFailed
//!                                  v
//!                               Failed (lùi lịch, tối đa bằng trần) --Tick đến hạn--> Pulling
//! ```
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
    /// Khoảng cách giữa hai lần kéo thành công.
    pub interval: DurationMs,
    /// Thời gian chờ sau lần lỗi đầu tiên. Mỗi lần lỗi liên tiếp sau đó gấp đôi.
    pub base_backoff: DurationMs,
    /// Thời gian chờ tối đa giữa hai lần thử.
    pub max_backoff: DurationMs,
}

impl Default for SyncPolicy {
    /// Mỗi 60 giây một lần; lỗi thì chờ 5 giây, gấp đôi mỗi lần, tối đa 60 giây.
    fn default() -> Self {
        Self {
            interval: DurationMs::from_secs(60),
            base_backoff: DurationMs::from_secs(5),
            max_backoff: DurationMs::from_secs(60),
        }
    }
}

/// Trạng thái của lịch kéo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Vừa khởi động, chưa kéo lần nào.
    Idle,
    /// Đang chờ kết quả kéo từ cloud.
    Pulling {
        /// Số lần đã lỗi liên tiếp trước lần này (0 là lần đầu).
        attempt: u32,
    },
    /// Kéo xong, chờ đến chu kỳ sau.
    Synced {
        /// Từ mốc này `Tick` sẽ kéo lần mới.
        next_pull_at: TimeMs,
    },
    /// Lần kéo vừa lỗi, đang chờ đến hạn thử lại.
    Failed {
        /// Số lần lỗi liên tiếp tính cả lần vừa rồi (từ 1).
        attempt: u32,
        /// Từ mốc này `Tick` sẽ thử lại.
        retry_at: TimeMs,
    },
}

/// Sự kiện đưa vào máy đồng bộ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Nhịp đồng hồ, mang thời điểm hiện tại.
    Tick(TimeMs),
    /// Kéo từ cloud thành công (thay đổi đã áp vào DB cục bộ, con trỏ đã dời).
    Pulled {
        /// Thời điểm xong.
        at: TimeMs,
    },
    /// Kéo từ cloud lỗi (không có mạng, cloud lỗi, áp giữa chừng lỗi...).
    PullFailed {
        /// Thời điểm lỗi.
        at: TimeMs,
    },
    /// Người vận hành bảo đồng bộ ngay. Bỏ qua nếu đang kéo.
    SyncNow,
}

/// Việc máy đồng bộ nhờ vỏ ngoài làm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Kéo thay đổi từ cloud (từ con trỏ đã lưu), áp vào DB cục bộ trong một giao dịch. Xong thì báo `Pulled` hoặc `PullFailed`.
    Pull,
    /// Ghi nhận lần kéo thành công: lúc này vỏ ngoài đẩy xuống máy chấm công.
    RecordSynced,
    /// Ghi nhận lần lỗi và giờ thử lại.
    ScheduleRetry {
        /// Số lần lỗi liên tiếp tính cả lần vừa rồi.
        attempt: u32,
        /// Giờ thử lại.
        retry_at: TimeMs,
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
        State::Idle | State::Pulling { .. } => None,
    }
}

/// **Bảng chuyển trạng thái**. Mỗi nhánh là một luật, đọc từ trên xuống là biết hệ thống làm gì.
///
/// Sự kiện không hợp với trạng thái (ví dụ `Pulled` đến muộn) bị bỏ qua, không đổi gì.
/// Không dùng `_ =>`: thêm trạng thái hoặc sự kiện mới thì trình biên dịch chỉ ra nhánh còn thiếu.
fn transition_table(state: State, event: Event, policy: &SyncPolicy) -> (State, Vec<Effect>) {
    match (state, event) {
        // ================= Formula: [Current State] -- Event --> [Next State] + [Effect] =================

        // Idle, Synced (đã đến hạn) -- Tick, SyncNow --> Pulling + Pull
        (State::Idle | State::Synced { .. }, Event::Tick(_) | Event::SyncNow) => {
            (State::Pulling { attempt: 0 }, vec![Effect::Pull])
        }

        // Idle, Synced -- kết quả đến muộn --> giữ nguyên
        (State::Idle | State::Synced { .. }, Event::Pulled { .. } | Event::PullFailed { .. }) => {
            (state, Vec::new())
        }

        // Pulling -- Pulled --> Synced + RecordSynced (hẹn chu kỳ sau)
        (State::Pulling { .. }, Event::Pulled { at }) => (
            State::Synced {
                next_pull_at: at.saturating_add(policy.interval),
            },
            vec![Effect::RecordSynced],
        ),

        // Pulling -- PullFailed --> Failed + ScheduleRetry
        (State::Pulling { attempt }, Event::PullFailed { at }) => {
            let attempt = attempt.saturating_add(1);
            let retry_at = at.saturating_add(backoff_delay(policy, attempt));
            (
                State::Failed { attempt, retry_at },
                vec![Effect::ScheduleRetry { attempt, retry_at }],
            )
        }

        // Pulling -- Tick, SyncNow --> Pulling (đang chờ cloud, không sinh việc mới)
        (State::Pulling { .. }, Event::Tick(_) | Event::SyncNow) => (state, Vec::new()),

        // Failed -- Tick (đã đến hạn) --> Pulling + Pull (giữ số lần lỗi để lùi lịch tiếp)
        (State::Failed { attempt, .. }, Event::Tick(_)) => {
            (State::Pulling { attempt }, vec![Effect::Pull])
        }

        // Failed -- SyncNow --> Pulling + Pull (bỏ qua giờ hẹn, đếm lỗi lại từ đầu)
        (State::Failed { .. }, Event::SyncNow) => {
            (State::Pulling { attempt: 0 }, vec![Effect::Pull])
        }

        // Failed -- kết quả đến muộn --> Failed
        (State::Failed { .. }, Event::Pulled { .. } | Event::PullFailed { .. }) => {
            (state, Vec::new())
        }
    }
}

/// Chuyển trạng thái: nhận trạng thái hiện tại, một sự kiện và chính sách; trả về trạng thái mới cùng danh sách Effect.
///
/// Hàm thuần: cùng đầu vào luôn cho cùng đầu ra. Hai bước:
/// 1. `Tick` chưa đến mốc của trạng thái (`Synced`, `Failed`) thì bỏ qua.
/// 2. [`transition_table`].
#[must_use = "Effect phải được thực thi (bỏ quên Pull là đồng bộ đứng im)"]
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
    #[must_use = "Effect phải được thực thi (bỏ quên Pull là đồng bộ đứng im)"]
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
