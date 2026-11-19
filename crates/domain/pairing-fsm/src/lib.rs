//! `pairing-fsm`: Máy trạng thái ghép một tài xế và một xe trong cửa sổ thời gian (mặc định 60 giây). Mỗi trụ một bản.
//!
//! # Input
//! - `Event::Identified` (người đã được xác minh, kèm `kind`, thời điểm).
//! - `Event::Rejected` (lý do từ chối).
//! - `Event::Tick` (mốc thời gian hiện tại).
//! - `Event::Reset`.
//!
//! # Output
//! - Trạng thái nằm yên: `Idle`, `HaveDriver`, `HaveVehicle`.
//! - `Paired` và `Expired` KHÔNG phải trạng thái nằm yên mà là **kết quả**, thể hiện bằng `Effect::Authorize` và
//!   `Effect::SessionExpired`; sau đó máy tự về `Idle`, không cần ai gửi `Reset`.
//! - `Vec<Effect>`: `Authorize(driver, vehicle)`, `Announce(Rejected)`, `SessionExpired { waiting }` (kèm bên đang chờ,
//!   để ghi nhật ký `pair_expired`).
//!
//! # Không làm
//! - Gọi I/O, đọc đồng hồ, sleep.
//! - Tự tra cứu người (việc của port `Directory`).
//! - Biết cột bơm hay máy chấm công.
//!
//! # Cách đọc code này
//! [`transition`] làm hai bước: (1) [`expire_stale_session`] bỏ phiên quá hạn; (2) [`transition_table`] là **bảng chuyển
//! trạng thái**: một `match` phẳng trên `(trạng thái, sự kiện)`, **mỗi nhánh là một luật**, có comment dạng
//! `A --sự kiện--> B`. Muốn biết hệ thống làm gì khi gặp một tình huống thì chỉ cần đọc bảng đó.
//!
//! # Cửa sổ thời gian
//! Mọi sự kiện có thời điểm (`Identified`, `Rejected`, `Tick`) đều kiểm tra phiên đang chờ **trước** khi xử lý: nếu đã quá
//! cửa sổ thì phiên cũ bị bỏ (`Effect::SessionExpired`) rồi sự kiện mới được xử lý trên máy sạch. Nhờ vậy FSM đúng dù
//! `Tick` đến trễ hay không đến: một xe tới 10 phút sau tài xế **không bao giờ** được ghép với tài xế đó.
//!
//! # Quy ước về thời gian (người gọi phải giữ)
//! - **Mọi `TimeMs` (`at` của sự kiện, mốc của `Tick`) phải cùng một đồng hồ: đồng hồ của ta** (port `Clock`). Không đưa giờ
//!   ghi trên event của máy chấm công vào đây: hai đồng hồ lệch nhau sẽ làm cửa sổ bị tính sai.
//! - **Sự kiện phải được đưa vào theo thứ tự thời gian.** Một sự kiện có `at` sớm hơn thời điểm bắt đầu phiên (ví dụ event bù
//!   đến muộn) không bị coi là quá hạn, vì khoảng cách tính bằng 0. Phía `adapter-hikvision` chịu trách nhiệm không đưa event cũ
//!   vào như event mới.
//! - Cửa sổ bằng 0 được nâng lên tối thiểu 1 ms (xem [`PairingFsm::with_window`]): cửa sổ 0 sẽ làm phiên hết hạn ngay trước khi
//!   người kế tiếp kịp ghép, tức là không bao giờ ghép được.
//!
//! Chi tiết ở `README.md` cùng thư mục.

#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]
// FSM: match phải liệt kê hết các trạng thái và sự kiện, không dùng `_ =>`, để thêm biến thể mới thì trình biên dịch báo chỗ cần sửa.
#![warn(
    clippy::wildcard_enum_match_arm,
    clippy::match_wildcard_for_single_variants
)]

use station_core::{DurationMs, IdentifiedParty, PartyKind, RejectReason, TimeMs};

/// Cấu hình mặc định thời gian chờ ghép cặp: 60 giây.
pub const DEFAULT_PAIRING_WINDOW_SECS: u64 = 60;

/// Trạng thái nằm yên của máy ghép cặp tài xế và xe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// Chưa có ai đang chờ.
    Idle,
    /// Đã xác thực được tài xế, đang chờ xe trong cửa sổ thời gian.
    HaveDriver {
        /// Thông tin tài xế đã xác thực.
        driver: IdentifiedParty,
        /// Mốc thời gian bắt đầu chờ xe.
        since: TimeMs,
    },
    /// Đã xác thực được xe, đang chờ tài xế trong cửa sổ thời gian.
    HaveVehicle {
        /// Thông tin xe đã xác thực.
        vehicle: IdentifiedParty,
        /// Mốc thời gian bắt đầu chờ tài xế.
        since: TimeMs,
    },
}

/// Sự kiện đưa vào máy ghép cặp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Một đối tượng (tài xế hoặc xe) vừa được xác thực hợp lệ.
    Identified {
        /// Đối tượng đã được xác thực.
        party: IdentifiedParty,
        /// Thời điểm nhận diện, theo đồng hồ của ta (không phải giờ ghi trên event của máy chấm công).
        at: TimeMs,
    },
    /// Một lượt quẹt bị từ chối (thẻ lạ, bị khóa, lỗi đọc...).
    Rejected {
        /// Lý do từ chối.
        reason: RejectReason,
        /// Thời điểm bị từ chối.
        at: TimeMs,
    },
    /// Nhịp đồng hồ hệ thống báo thời điểm hiện tại để kiểm tra hết hạn. Cùng đồng hồ với `at` của các sự kiện khác.
    Tick(TimeMs),
    /// Hủy phiên đang chờ, đưa máy về `Idle`.
    Reset,
}

/// Tác dụng phụ (hiệu ứng) sinh ra khi máy trạng thái chuyển bước.
///
/// Thứ tự trong danh sách: `SessionExpired` (nếu có) luôn đứng trước các Effect của chính sự kiện đang xử lý.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Đã ghép cặp thành công: cấp quyền bơm cho tài xế và xe. Sau Effect này máy đã về `Idle`.
    Authorize {
        /// Thông tin tài xế.
        driver: IdentifiedParty,
        /// Thông tin xe.
        vehicle: IdentifiedParty,
    },
    /// Phát âm thanh / thông báo lý do bị từ chối.
    Announce(RejectReason),
    /// Phiên đang chờ đã quá cửa sổ thời gian và bị bỏ. Mang theo bên đã chờ (tài xế hoặc xe) để ghi nhật ký `pair_expired`.
    SessionExpired {
        /// Bên đã được xác thực và chờ bên kia nhưng không có ai tới kịp.
        waiting: IdentifiedParty,
    },
}

/// Sự kiện đã chuẩn hóa cho bảng chuyển trạng thái.
///
/// `Event::Identified` được tách theo loại (tài xế hoặc xe) để mỗi nhánh của [`transition_table`] là một luật phẳng, không
/// cần `if` (điều kiện `if` làm trình biên dịch không kiểm tra được đủ trường hợp). Thời điểm của `Rejected` và `Tick` đã
/// được dùng ở bước bỏ phiên quá hạn nên không cần giữ lại.
enum Input {
    /// Một tài xế vừa được xác thực.
    DriverIdentified { party: IdentifiedParty, at: TimeMs },
    /// Một xe vừa được xác thực.
    VehicleIdentified { party: IdentifiedParty, at: TimeMs },
    /// Một lượt quẹt bị từ chối.
    Rejected(RejectReason),
    /// Nhịp đồng hồ.
    Tick,
    /// Hủy phiên đang chờ.
    Reset,
}

impl From<Event> for Input {
    fn from(event: Event) -> Self {
        match event {
            Event::Identified { party, at } => match party.kind {
                PartyKind::Driver => Self::DriverIdentified { party, at },
                PartyKind::Vehicle => Self::VehicleIdentified { party, at },
            },
            Event::Rejected { reason, at: _ } => Self::Rejected(reason),
            Event::Tick(_) => Self::Tick,
            Event::Reset => Self::Reset,
        }
    }
}

/// Thời điểm của sự kiện, nếu có (`Reset` không mang thời gian).
const fn event_time(event: &Event) -> Option<TimeMs> {
    match event {
        Event::Identified { at, .. } | Event::Rejected { at, .. } => Some(*at),
        Event::Tick(now) => Some(*now),
        Event::Reset => None,
    }
}

/// Phiên bắt đầu từ `since` đã quá cửa sổ `window` tại thời điểm `now` chưa (đúng bằng cửa sổ thì coi là hết hạn).
fn is_stale(since: TimeMs, now: TimeMs, window: DurationMs) -> bool {
    now.saturating_since(since) >= window
}

/// BƯỚC 1: bỏ phiên đang chờ nếu đã quá cửa sổ tại thời điểm của sự kiện. Chạy TRƯỚC [`transition_table`].
///
/// - `HaveDriver` hoặc `HaveVehicle` quá hạn --> `Idle` + `Effect::SessionExpired { waiting }`
/// - còn hạn, hoặc đang `Idle`, hoặc sự kiện không có thời điểm (`Reset`) --> giữ nguyên, không Effect
fn expire_stale_session(state: State, event: &Event, window: DurationMs) -> (State, Vec<Effect>) {
    let Some(now) = event_time(event) else {
        return (state, Vec::new());
    };
    match state {
        State::Idle => (State::Idle, Vec::new()),
        State::HaveDriver { driver, since } => {
            if is_stale(since, now, window) {
                (
                    State::Idle,
                    vec![Effect::SessionExpired { waiting: driver }],
                )
            } else {
                (State::HaveDriver { driver, since }, Vec::new())
            }
        }
        State::HaveVehicle { vehicle, since } => {
            if is_stale(since, now, window) {
                (
                    State::Idle,
                    vec![Effect::SessionExpired { waiting: vehicle }],
                )
            } else {
                (State::HaveVehicle { vehicle, since }, Vec::new())
            }
        }
    }
}

/// BƯỚC 2: **bảng chuyển trạng thái**. Mỗi nhánh là một luật, đọc từ trên xuống là biết hệ thống làm gì.
///
/// 15 nhánh = 3 trạng thái (`Idle`, `HaveDriver`, `HaveVehicle`) nhân 5 loại sự kiện (tài xế, xe, bị từ chối, `Tick`,
/// `Reset`). Không dùng `_ =>`: thêm trạng thái hoặc sự kiện mới thì trình biên dịch chỉ ra nhánh còn thiếu.
fn transition_table(state: State, input: Input) -> (State, Vec<Effect>) {
    match (state, input) {
        // ================= Formula: [Current State] -- Event --> [Next State] + [Effect] =================

        // ----------------- State::Idle -----------------
        // Idle -- DriverIdentified --> HaveDriver
        (State::Idle, Input::DriverIdentified { party, at }) => (
            State::HaveDriver {
                driver: party,
                since: at,
            },
            Vec::new(),
        ),

        // Idle -- VehicleIdentified --> HaveVehicle
        (State::Idle, Input::VehicleIdentified { party, at }) => (
            State::HaveVehicle {
                vehicle: party,
                since: at,
            },
            Vec::new(),
        ),

        // Idle -- Rejected --> Idle + Announce(reason)
        (State::Idle, Input::Rejected(reason)) => (State::Idle, vec![Effect::Announce(reason)]),

        // Idle -- Tick --> Idle
        (State::Idle, Input::Tick) => (State::Idle, Vec::new()),

        // Idle -- Reset --> Idle
        (State::Idle, Input::Reset) => (State::Idle, Vec::new()),

        // ----------------- State::HaveDriver -----------------
        // HaveDriver -- DriverIdentified (another) --> HaveDriver (replace driver & refresh timeout)
        (State::HaveDriver { .. }, Input::DriverIdentified { party, at }) => (
            State::HaveDriver {
                driver: party,
                since: at,
            },
            Vec::new(),
        ),

        // HaveDriver -- VehicleIdentified --> Idle + Authorize(driver, vehicle)
        (State::HaveDriver { driver, .. }, Input::VehicleIdentified { party, .. }) => (
            State::Idle,
            vec![Effect::Authorize {
                driver,
                vehicle: party,
            }],
        ),

        // HaveDriver -- Rejected --> HaveDriver + Announce(reason)
        (State::HaveDriver { driver, since }, Input::Rejected(reason)) => (
            State::HaveDriver { driver, since },
            vec![Effect::Announce(reason)],
        ),

        // HaveDriver -- Tick --> HaveDriver
        (State::HaveDriver { driver, since }, Input::Tick) => {
            (State::HaveDriver { driver, since }, Vec::new())
        }

        // HaveDriver -- Reset --> Idle
        (State::HaveDriver { .. }, Input::Reset) => (State::Idle, Vec::new()),

        // ----------------- State::HaveVehicle -----------------
        // HaveVehicle -- DriverIdentified --> Idle + Authorize(driver, vehicle)
        (State::HaveVehicle { vehicle, .. }, Input::DriverIdentified { party, .. }) => (
            State::Idle,
            vec![Effect::Authorize {
                driver: party,
                vehicle,
            }],
        ),

        // HaveVehicle -- VehicleIdentified (another) --> HaveVehicle (replace vehicle & refresh timeout)
        (State::HaveVehicle { .. }, Input::VehicleIdentified { party, at }) => (
            State::HaveVehicle {
                vehicle: party,
                since: at,
            },
            Vec::new(),
        ),

        // HaveVehicle -- Rejected --> HaveVehicle + Announce(reason)
        (State::HaveVehicle { vehicle, since }, Input::Rejected(reason)) => (
            State::HaveVehicle { vehicle, since },
            vec![Effect::Announce(reason)],
        ),

        // HaveVehicle -- Tick --> HaveVehicle
        (State::HaveVehicle { vehicle, since }, Input::Tick) => {
            (State::HaveVehicle { vehicle, since }, Vec::new())
        }

        // HaveVehicle -- Reset --> Idle
        (State::HaveVehicle { .. }, Input::Reset) => (State::Idle, Vec::new()),
    }
}

/// Chuyển trạng thái: nhận trạng thái hiện tại, một sự kiện và cửa sổ chờ; trả về trạng thái mới cùng danh sách Effect.
///
/// Hàm thuần: cùng đầu vào luôn cho cùng đầu ra. Hai bước: [`expire_stale_session`] rồi [`transition_table`].
#[must_use = "Effect phải được thực thi (bỏ quên Authorize là mất lượt mở khóa)"]
pub fn transition(state: State, event: Event, window: DurationMs) -> (State, Vec<Effect>) {
    // Bước 1: bỏ phiên quá hạn (nếu có), có thể sinh SessionExpired.
    let (state, mut effects) = expire_stale_session(state, &event, window);
    // Bước 2: áp bảng chuyển trạng thái trên máy đã sạch.
    let (state, more) = transition_table(state, Input::from(event));
    effects.extend(more);
    (state, effects)
}

/// Máy trạng thái ghép cặp tài xế và xe (mỗi trụ bơm một bản).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingFsm {
    /// Trạng thái hiện tại của phiên ghép cặp .
    state: State,
    /// Thời gian chờ tối đa giữa 2 lượt quẹt tài xế và xe (cửa sổ thời gian, mặc định 60 giây).
    window: DurationMs,
}

impl PairingFsm {
    /// Khởi tạo máy trạng thái ở `Idle` với thời gian chờ mặc định (60 giây).
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: State::Idle,
            window: DurationMs::from_secs(DEFAULT_PAIRING_WINDOW_SECS),
        }
    }

    /// Khởi tạo máy trạng thái với thời gian chờ tùy chỉnh.
    ///
    /// Cửa sổ 0 được nâng lên 1 ms: với cửa sổ 0 mọi phiên hết hạn ngay trước khi sự kiện kế kịp ghép, tức là không bao giờ
    /// ghép được. (Nâng lên 1 ms thì hai sự kiện cùng một mili giây vẫn ghép được.)
    #[must_use]
    pub const fn with_window(window: DurationMs) -> Self {
        let window = if window.0 == 0 { DurationMs(1) } else { window };
        Self {
            state: State::Idle,
            window,
        }
    }

    /// Xem trạng thái hiện tại.
    #[must_use]
    pub const fn state(&self) -> &State {
        &self.state
    }

    /// Thời gian cửa sổ chờ ghép cặp.
    #[must_use]
    pub const fn window(&self) -> DurationMs {
        self.window
    }

    /// Đưa sự kiện vào máy trạng thái và nhận danh sách hiệu ứng cần thực hiện.
    #[must_use = "Effect phải được thực thi (bỏ quên Authorize là mất lượt mở khóa)"]
    pub fn handle(&mut self, event: Event) -> Vec<Effect> {
        let current_state = std::mem::replace(&mut self.state, State::Idle);
        let (next_state, effects) = transition(current_state, event, self.window);
        self.state = next_state;
        effects
    }
}

impl Default for PairingFsm {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
