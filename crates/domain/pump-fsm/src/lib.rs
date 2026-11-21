//! `pump-fsm`: Máy trạng thái một cột bơm: khóa, mở, chờ bóp cò, bơm, khóa lại. Luôn ưu tiên khóa.
//!
//! # Input
//! - `Event::Authorized { limit_ml, at }` (lệnh cho phép bơm sau khi đã xác thực tài xế và xe).
//! - `Event::Reply` (ACK phản hồi hoặc báo cáo trạng thái định kỳ từ bộ số Montech).
//! - `Event::CommandRejected { cmd, reason }` (lệnh bị bộ số từ chối hoặc lỗi đường truyền).
//! - `Event::Tick(TimeMs)` (nhịp đồng hồ để kiểm tra hết hạn chờ bóp cò).
//! - `Event::Cancel` (hủy phiên bơm), `Event::Retry` (thử khóa lại sau sự cố).
//!
//! # Output
//! - Trạng thái: `Connecting`, `Locked`, `Enabling`, `Ready`, `Pumping`, `Locking`, `Faulted`.
//! - `Vec<Effect>`: `Send(cmd)`, `Announce(kind)`, `Record(outcome)`, `Alert(msg)`.
//!
//! # Không làm
//! - Gọi serial, đọc đồng hồ, sleep.
//! - Lưu trạng thái xuống DB (khởi động lại luôn khóa, nên không cần).
//! - Biết người dùng là ai (việc của luồng xác thực / `pairing-fsm`).
//!
//! # Cách đọc code này
//! [`transition`] là **bảng chuyển trạng thái**: một `match` phẳng trên `(trạng thái, sự kiện)`, **mỗi nhánh là một luật**, có comment dạng
//! `// [Current State] -- Event --> [Next State] + [Effect]`. Muốn biết hệ thống làm gì khi gặp một tình huống thì chỉ cần đọc bảng đó.
//!
//! # Chu trình Montech & An toàn
//! - **Kết nối (Connecting)**: ngay khi nối được bộ số: `0x01 RemoteOn` (một lần, giữ mãi, **không có chế độ thủ công**) -> ACK -> `0x02 AllowOff` (khóa) -> ACK -> `Locked`.
//! - **Mở khóa van tuần tự (Enabling)**: có xác thực thì `0x02 AllowOn` -> nhận ACK gửi `0x03 SetLimit(Ml)`. ACK SetLimit thì sang `Ready`, loa báo sẵn sàng bóp cò.
//! - **Khóa van an toàn (Locking)**: hết phiên thì chỉ gửi `0x02 AllowOff` (cắt dòng xăng ngay) -> ACK thì `Locked`. **Không bao giờ gửi `RemoteOff`**.
//! - **Hoàn nguyên khi bị từ chối**: Nếu lệnh `0x03 SetLimit` bị từ chối, FSM lập tức gửi `0x02 AllowOff` để thu hồi quyền xả xăng.
//! - **Bơm ngoài hệ thống khi đang Locked**: Nếu phát hiện số nhảy trong lúc đang khóa, FSM lập tức gửi `AllowOff` và phát cảnh báo an ninh `Alert`.
//! - **Cô lập sự cố (Faulted)**: Nếu lệnh khóa van bị lỗi hoặc từ chối, FSM chuyển sang `Faulted`, cô lập cột bơm và chờ người can thiệp `Retry`.
//!
//! Chi tiết ở `README.md` cùng thư mục.

#![deny(clippy::print_stdout, clippy::print_stderr, clippy::dbg_macro)]
// FSM: match phải liệt kê hết các trạng thái và sự kiện, không dùng `_ =>`, để thêm biến thể mới thì trình biên dịch báo chỗ cần sửa.
#![warn(
    clippy::wildcard_enum_match_arm,
    clippy::match_wildcard_for_single_variants
)]

use station_core::{DurationMs, Ml, TimeMs};

/// Thời gian chờ bóp cò mặc định trước khi nhắc nhở: 20 giây.
pub const DEFAULT_REMIND_TIMEOUT_SECS: u64 = 20;

/// Thời gian chờ bóp cò tối đa mặc định trước khi tự động khóa: 60 giây.
pub const DEFAULT_READY_TIMEOUT_SECS: u64 = 60;

/// Cấu hình thời gian cho cột bơm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PumpConfig {
    /// Thời gian chờ trước khi nhắc nhở bóp cò (mặc định 20 giây).
    pub remind_timeout: DurationMs,
    /// Thời gian chờ tối đa ở trạng thái Ready trước khi tự khóa (mặc định 60 giây).
    pub ready_timeout: DurationMs,
}

impl Default for PumpConfig {
    fn default() -> Self {
        Self {
            remind_timeout: DurationMs::from_secs(DEFAULT_REMIND_TIMEOUT_SECS),
            ready_timeout: DurationMs::from_secs(DEFAULT_READY_TIMEOUT_SECS),
        }
    }
}

/// Trạng thái hoạt động vật lý của bộ số Montech báo về.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceStatus {
    /// Rảnh rỗi (cò vòi đang gác, không có dòng chảy).
    Idle,
    /// Đang bơm (cò đang bóp, xăng đang chảy).
    Pumping,
    /// Đã bơm xong một lượt.
    Finished,
}

/// Lệnh điều khiển gửi xuống bộ số Montech qua RS-485.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PumpCommand {
    /// 0x01 ON: Bật chế độ điều khiển từ xa.
    RemoteOn,
    /// 0x02 ON: Cho phép bơm (mở van).
    AllowOn,
    /// 0x02 OFF: Cấm bơm (đóng van).
    AllowOff,
    /// 0x03: Đặt hạn mức số lít (ml).
    SetLimit(Ml),
    /// 0x04 / 0x06: Đọc trạng thái bộ số.
    ReadStatus,
}

/// Phản hồi từ bộ số Montech.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceReply {
    /// Phản hồi ACK thành công cho lệnh vừa gửi.
    Ack(PumpCommand),
    /// Báo cáo trạng thái định kỳ từ bộ số.
    Status {
        /// Trạng thái hoạt động vật lý.
        state: DeviceStatus,
        /// Lượng xăng đã bơm được tính đến hiện tại.
        dispensed_ml: Ml,
        /// Số thứ tự lượt bơm / giao dịch.
        seq: u32,
    },
}

/// Loại thông báo âm thanh phát ra loa tại trụ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptKind {
    /// Cột bơm đã sẵn sàng, mời bóp cò.
    Ready,
    /// Nhắc nhở bóp cò vòi bơm (sau 20 giây chưa bóp cò).
    RemindPrompt,
    /// Cột bơm đã khóa, trở về rảnh rỗi.
    Idle,
    /// Hết thời gian chờ (quá 60 giây không bóp cò).
    Timeout,
    /// Lỗi mở bơm hoặc sự cố.
    Error,
}

/// Kết quả của một phiên bơm ghi vào cơ sở dữ liệu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PumpOutcome {
    /// Bơm hoàn thành thành công.
    Completed {
        /// Số mililít xăng đã bơm thực tế.
        dispensed_ml: Ml,
        /// Số thứ tự lượt bơm từ bộ số.
        seq: u32,
    },
    /// Quá thời gian chờ bóp cò (60 giây).
    TimedOut,
    /// Bị hủy bởi người dùng hoặc hệ thống khi chưa bơm.
    Cancelled,
    /// Bị hủy hoặc mất kết nối giữa chừng khi đang bơm dở.
    Aborted {
        /// Lượng xăng đã kịp bơm được trước khi dừng.
        dispensed_ml: Ml,
    },
    /// Mở khóa van thất bại.
    EnableFailed,
}

/// Tác dụng phụ (hiệu ứng) sinh ra từ máy trạng thái cột bơm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Gửi một lệnh phần cứng xuống bộ số qua RS-485.
    Send(PumpCommand),
    /// Phát âm thanh / loa thông báo tại trụ.
    Announce(PromptKind),
    /// Ghi nhận kết quả phiên bơm vào cơ sở dữ liệu.
    Record(PumpOutcome),
    /// Cảnh báo an ninh hoặc sự cố khẩn cấp.
    Alert(String),
}

/// Các bước chi tiết trong quá trình mở khóa van (Enabling).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnablingStep {
    /// Chờ ACK của lệnh AllowOn (0x02 ON).
    AwaitingAllowOn {
        /// Hạn mức ml sẽ đặt.
        limit_ml: Ml,
    },
    /// Chờ ACK của lệnh SetLimit (0x03).
    AwaitingSetLimit {
        /// Hạn mức ml đã gửi cài đặt.
        limit_ml: Ml,
    },
}

/// Các bước chi tiết trong quá trình đóng khóa van (Locking).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockingStep {
    /// Chờ ACK của lệnh AllowOff (0x02 OFF) để ngắt van bơm.
    AwaitingAllowOff,
}

/// Trạng thái của cột bơm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// Vừa nối bộ số: đã gửi `RemoteOn` (0x01 ON), chờ ACK. Chưa nhận việc. Sau ACK thì khóa (`AllowOff`) rồi mới `Locked`.
    Connecting,
    /// Cột bơm đang bị khóa an toàn (van đóng, không cho phép bơm).
    Locked,
    /// Đang trong quá trình mở khóa tuần tự (0x02 ON -> 0x03 SetLimit).
    Enabling(EnablingStep),
    /// Cột bơm đã mở van và cài hạn mức, đang chờ tài xế bóp cò.
    Ready {
        /// Hạn mức xăng tối đa được phép bơm.
        limit_ml: Ml,
        /// Mốc thời gian bắt đầu chuyển sang Ready (dùng cho timeout).
        ready_since: Option<TimeMs>,
        /// Đã phát âm nhắc nhở sau 20s chưa (chỉ nhắc đúng một lần).
        reminded: bool,
    },
    /// Cò vòi đã bóp, xăng đang chảy qua bộ số.
    Pumping {
        /// Hạn mức đã cài đặt.
        limit_ml: Ml,
        /// Lượng xăng đã chảy tính đến thời điểm hiện tại.
        dispensed_ml: Ml,
    },
    /// Đang khóa: đã gửi 0x02 OFF, chờ ACK.
    Locking(LockingStep),
    /// Sự cố nghiêm trọng (ví dụ lệnh khóa van bị từ chối hoặc kẹt cơ khí). Cần can thiệp!
    Faulted {
        /// Lý do dẫn đến trạng thái sự cố.
        reason: String,
    },
}

/// Sự kiện đưa vào máy trạng thái cột bơm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Yêu cầu mở bơm sau khi xác thực thành công (kèm hạn mức số lít).
    Authorized {
        /// Hạn mức số lít cho phép bơm.
        limit_ml: Ml,
        /// Thời điểm cấp quyền.
        at: TimeMs,
    },
    /// Phản hồi từ bộ số Montech.
    Reply(DeviceReply),
    /// Một lệnh gửi xuống bộ số bị từ chối hoặc lỗi giao tiếp.
    CommandRejected {
        /// Lệnh bị từ chối.
        cmd: PumpCommand,
        /// Lý do từ chối.
        reason: String,
    },
    /// Nhịp thời gian từ đồng hồ hệ thống.
    Tick(TimeMs),
    /// Lệnh hủy phiên bơm (từ người dùng hoặc hệ thống).
    Cancel,
    /// Lệnh can thiệp thử khóa lại sau khi bị sự cố Faulted.
    Retry,
}

/// Bảng chuyển trạng thái phẳng cho cột bơm.
///
/// Mỗi nhánh là một luật chuyển đổi, tuân theo công thức:
/// `[Current State] -- Event --> [Next State] + [Effect]`
fn transition_table(state: State, event: Event, config: &PumpConfig) -> (State, Vec<Effect>) {
    match (state, event) {
        // ================= Formula: [Current State] -- Event --> [Next State] + [Effect] =================

        // ----------------- State::Connecting -----------------
        // [Connecting] -- Ack(RemoteOn) --> [Locking(AwaitingAllowOff)] + Send(AllowOff)   (nối xong thì khóa ngay)
        (State::Connecting, Event::Reply(DeviceReply::Ack(PumpCommand::RemoteOn))) => (
            State::Locking(LockingStep::AwaitingAllowOff),
            vec![Effect::Send(PumpCommand::AllowOff)],
        ),

        // [Connecting] -- CommandRejected --> [Faulted] + Alert   (không bật được điều khiển từ xa thì không dám nhận việc)
        (State::Connecting, Event::CommandRejected { cmd, reason }) => (
            State::Faulted {
                reason: format!("Không bật được điều khiển từ xa ({cmd:?}): {reason}"),
            },
            vec![Effect::Alert(format!(
                "Bộ số không nhận RemoteOn ({cmd:?}): {reason}"
            ))],
        ),

        // [Connecting] -- Other Reply | Tick | Authorized | Cancel | Retry --> [Connecting]
        (State::Connecting, Event::Reply(_))
        | (State::Connecting, Event::Tick(_))
        | (State::Connecting, Event::Authorized { .. })
        | (State::Connecting, Event::Cancel)
        | (State::Connecting, Event::Retry) => (State::Connecting, Vec::new()),

        // ----------------- State::Locked -----------------
        // [Locked] -- Authorized(limit) --> [Enabling(AwaitingAllowOn)] + Send(AllowOn)
        (State::Locked, Event::Authorized { limit_ml, at: _ }) => (
            State::Enabling(EnablingStep::AwaitingAllowOn { limit_ml }),
            vec![Effect::Send(PumpCommand::AllowOn)],
        ),

        // [Locked] -- Status(Pumping) [Bơm trộm/bơm ngoài hệ thống] --> [Locking(AwaitingAllowOff)] + Alert + Send(AllowOff)
        (
            State::Locked,
            Event::Reply(DeviceReply::Status {
                state: DeviceStatus::Pumping,
                dispensed_ml,
                seq: _,
            }),
        ) => (
            State::Locking(LockingStep::AwaitingAllowOff),
            vec![
                Effect::Alert(format!(
                    "Cảnh báo: Bơm ngoài hệ thống khi đang Locked! Đã chảy {dispensed_ml:?}"
                )),
                Effect::Send(PumpCommand::AllowOff),
            ],
        ),

        // [Locked] -- Other Reply | CommandRejected | Tick | Cancel | Retry --> [Locked]
        (State::Locked, Event::Reply(_))
        | (State::Locked, Event::CommandRejected { .. })
        | (State::Locked, Event::Tick(_))
        | (State::Locked, Event::Cancel)
        | (State::Locked, Event::Retry) => (State::Locked, Vec::new()),

        // ----------------- State::Enabling -----------------
        // [Enabling(AwaitingAllowOn)] -- Ack(AllowOn) --> [Enabling(AwaitingSetLimit)] + Send(SetLimit)
        (
            State::Enabling(EnablingStep::AwaitingAllowOn { limit_ml }),
            Event::Reply(DeviceReply::Ack(PumpCommand::AllowOn)),
        ) => (
            State::Enabling(EnablingStep::AwaitingSetLimit { limit_ml }),
            vec![Effect::Send(PumpCommand::SetLimit(limit_ml))],
        ),

        // [Enabling(AwaitingSetLimit)] -- Ack(SetLimit) --> [Ready] + Announce(Ready)
        (
            State::Enabling(EnablingStep::AwaitingSetLimit { limit_ml }),
            Event::Reply(DeviceReply::Ack(PumpCommand::SetLimit(_))),
        ) => (
            State::Ready {
                limit_ml,
                ready_since: None,
                reminded: false,
            },
            vec![Effect::Announce(PromptKind::Ready)],
        ),

        // [Enabling(AwaitingSetLimit)] -- CommandRejected(SetLimit) --> [Locking(AwaitingAllowOff)] + Record(EnableFailed) + Announce(Error) + Send(AllowOff)
        // Quy tắc an toàn: 0x03 bị từ chối thì PHẢI hoàn nguyên ngay lệnh 0x02 OFF để đóng van!
        (
            State::Enabling(EnablingStep::AwaitingSetLimit { .. }),
            Event::CommandRejected {
                cmd: PumpCommand::SetLimit(_),
                reason: _,
            },
        ) => (
            State::Locking(LockingStep::AwaitingAllowOff),
            vec![
                Effect::Record(PumpOutcome::EnableFailed),
                Effect::Announce(PromptKind::Error),
                Effect::Send(PumpCommand::AllowOff),
            ],
        ),

        // [Enabling] -- Other CommandRejected --> [Locked] + Alert + Record(EnableFailed) + Announce(Error)
        (State::Enabling(_), Event::CommandRejected { cmd, reason }) => (
            State::Locked,
            vec![
                Effect::Alert(format!("Lỗi mở van ở lệnh {cmd:?}: {reason}")),
                Effect::Record(PumpOutcome::EnableFailed),
                Effect::Announce(PromptKind::Error),
            ],
        ),

        // [Enabling] -- Cancel --> [Locking(AwaitingAllowOff)] + Record(Cancelled) + Send(AllowOff)
        (State::Enabling(_), Event::Cancel) => (
            State::Locking(LockingStep::AwaitingAllowOff),
            vec![
                Effect::Record(PumpOutcome::Cancelled),
                Effect::Send(PumpCommand::AllowOff),
            ],
        ),

        // [Enabling] -- Other Reply | Tick | Authorized | Retry --> [Enabling]
        (State::Enabling(step_kind), Event::Reply(_))
        | (State::Enabling(step_kind), Event::Tick(_))
        | (State::Enabling(step_kind), Event::Authorized { .. })
        | (State::Enabling(step_kind), Event::Retry) => (State::Enabling(step_kind), Vec::new()),

        // ----------------- State::Ready -----------------
        // [Ready] -- Status(Pumping) [Bóp cò thành công] --> [Pumping]
        (
            State::Ready { limit_ml, .. },
            Event::Reply(DeviceReply::Status {
                state: DeviceStatus::Pumping,
                dispensed_ml,
                seq: _,
            }),
        ) => (
            State::Pumping {
                limit_ml,
                dispensed_ml,
            },
            Vec::new(),
        ),

        // [Ready] -- Cancel --> [Locking(AwaitingAllowOff)] + Record(Cancelled) + Send(AllowOff)
        (State::Ready { .. }, Event::Cancel) => (
            State::Locking(LockingStep::AwaitingAllowOff),
            vec![
                Effect::Record(PumpOutcome::Cancelled),
                Effect::Send(PumpCommand::AllowOff),
            ],
        ),

        // [Ready] -- Tick(now) --> Kiểm tra nhắc nhở (20s) hoặc hết hạn chờ (60s)
        (
            State::Ready {
                limit_ml,
                ready_since,
                reminded,
            },
            Event::Tick(now),
        ) => {
            let start = ready_since.unwrap_or(now);
            let elapsed = now.saturating_since(start);

            if elapsed >= config.ready_timeout {
                // Quá 60 giây không bóp cò: tự động khóa và ghi TimedOut
                (
                    State::Locking(LockingStep::AwaitingAllowOff),
                    vec![
                        Effect::Record(PumpOutcome::TimedOut),
                        Effect::Announce(PromptKind::Timeout),
                        Effect::Send(PumpCommand::AllowOff),
                    ],
                )
            } else if elapsed >= config.remind_timeout && !reminded {
                // Quá 20 giây chưa bóp cò: phát âm nhắc nhở đúng một lần
                (
                    State::Ready {
                        limit_ml,
                        ready_since: Some(start),
                        reminded: true,
                    },
                    vec![Effect::Announce(PromptKind::RemindPrompt)],
                )
            } else {
                (
                    State::Ready {
                        limit_ml,
                        ready_since: Some(start),
                        reminded,
                    },
                    Vec::new(),
                )
            }
        }

        // [Ready] -- Other Reply | CommandRejected | Authorized | Retry --> [Ready]
        (
            State::Ready {
                limit_ml,
                ready_since,
                reminded,
            },
            Event::Reply(_),
        )
        | (
            State::Ready {
                limit_ml,
                ready_since,
                reminded,
            },
            Event::CommandRejected { .. },
        )
        | (
            State::Ready {
                limit_ml,
                ready_since,
                reminded,
            },
            Event::Authorized { .. },
        )
        | (
            State::Ready {
                limit_ml,
                ready_since,
                reminded,
            },
            Event::Retry,
        ) => (
            State::Ready {
                limit_ml,
                ready_since,
                reminded,
            },
            Vec::new(),
        ),

        // ----------------- State::Pumping -----------------
        // [Pumping] -- Status(Pumping) --> Cập nhật số ml [Pumping]
        (
            State::Pumping { limit_ml, .. },
            Event::Reply(DeviceReply::Status {
                state: DeviceStatus::Pumping,
                dispensed_ml,
                seq: _,
            }),
        ) => (
            State::Pumping {
                limit_ml,
                dispensed_ml,
            },
            Vec::new(),
        ),

        // [Pumping] -- Status(Finished) --> [Locking(AwaitingAllowOff)] + Record(Completed) + Send(AllowOff)
        (
            State::Pumping { .. },
            Event::Reply(DeviceReply::Status {
                state: DeviceStatus::Finished,
                dispensed_ml,
                seq,
            }),
        ) => (
            State::Locking(LockingStep::AwaitingAllowOff),
            vec![
                Effect::Record(PumpOutcome::Completed { dispensed_ml, seq }),
                Effect::Send(PumpCommand::AllowOff),
            ],
        ),

        // [Pumping] -- Cancel --> [Locking(AwaitingAllowOff)] + Record(Aborted) + Send(AllowOff)
        (State::Pumping { dispensed_ml, .. }, Event::Cancel) => (
            State::Locking(LockingStep::AwaitingAllowOff),
            vec![
                Effect::Record(PumpOutcome::Aborted { dispensed_ml }),
                Effect::Send(PumpCommand::AllowOff),
            ],
        ),

        // [Pumping] -- CommandRejected --> [Locking(AwaitingAllowOff)] + Alert + Record(Aborted) + Send(AllowOff)
        (State::Pumping { dispensed_ml, .. }, Event::CommandRejected { cmd, reason }) => (
            State::Locking(LockingStep::AwaitingAllowOff),
            vec![
                Effect::Alert(format!("Lỗi kết nối khi đang bơm ({cmd:?}): {reason}")),
                Effect::Record(PumpOutcome::Aborted { dispensed_ml }),
                Effect::Send(PumpCommand::AllowOff),
            ],
        ),

        // [Pumping] -- Other Reply | Tick | Authorized | Retry --> [Pumping]
        (
            State::Pumping {
                limit_ml,
                dispensed_ml,
            },
            Event::Reply(_),
        )
        | (
            State::Pumping {
                limit_ml,
                dispensed_ml,
            },
            Event::Tick(_),
        )
        | (
            State::Pumping {
                limit_ml,
                dispensed_ml,
            },
            Event::Authorized { .. },
        )
        | (
            State::Pumping {
                limit_ml,
                dispensed_ml,
            },
            Event::Retry,
        ) => (
            State::Pumping {
                limit_ml,
                dispensed_ml,
            },
            Vec::new(),
        ),

        // ----------------- State::Locking -----------------
        // [Locking(AwaitingAllowOff)] -- Ack(AllowOff) --> [Locked] + Announce(Idle)
        (
            State::Locking(LockingStep::AwaitingAllowOff),
            Event::Reply(DeviceReply::Ack(PumpCommand::AllowOff)),
        ) => (State::Locked, vec![Effect::Announce(PromptKind::Idle)]),

        // [Locking] -- CommandRejected --> FAULTED! Cực kỳ nguy hiểm: van hoặc đường truyền không ngắt được!
        (State::Locking(_), Event::CommandRejected { cmd, reason }) => (
            State::Faulted {
                reason: format!("Khóa van thất bại ở lệnh {cmd:?}: {reason}"),
            },
            vec![Effect::Alert(format!(
                "NGUY HIỂM: Van cột bơm không thể khóa ({cmd:?}): {reason}"
            ))],
        ),

        // [Locking] -- Other Reply | Tick | Authorized | Cancel | Retry --> [Locking]
        (State::Locking(step_kind), Event::Reply(_))
        | (State::Locking(step_kind), Event::Tick(_))
        | (State::Locking(step_kind), Event::Authorized { .. })
        | (State::Locking(step_kind), Event::Cancel)
        | (State::Locking(step_kind), Event::Retry) => (State::Locking(step_kind), Vec::new()),

        // ----------------- State::Faulted -----------------
        // [Faulted] -- Retry --> [Connecting] + Send(RemoteOn)   (làm lại từ đầu: bật điều khiển từ xa rồi khóa)
        (State::Faulted { .. }, Event::Retry) => {
            (State::Connecting, vec![Effect::Send(PumpCommand::RemoteOn)])
        }

        // [Faulted] -- Authorized --> [Faulted] + Announce(Error)
        (State::Faulted { reason }, Event::Authorized { .. }) => (
            State::Faulted { reason },
            vec![Effect::Announce(PromptKind::Error)],
        ),

        // [Faulted] -- Other Reply | CommandRejected | Tick | Cancel --> [Faulted]
        (State::Faulted { reason }, Event::Reply(_))
        | (State::Faulted { reason }, Event::CommandRejected { .. })
        | (State::Faulted { reason }, Event::Tick(_))
        | (State::Faulted { reason }, Event::Cancel) => (State::Faulted { reason }, Vec::new()),
    }
}

/// Hàm chuyển trạng thái thuần túy cho cột bơm.
///
/// Trả về `(trạng thái mới, danh sách effect)`. Effect phải được bên ngoài thực thi
/// (gửi lệnh phần cứng, ghi log hoặc phát âm thanh).
#[must_use = "Effect phải được thực thi để gửi lệnh hoặc ghi nhận giao dịch"]
pub fn transition(state: State, event: Event, config: &PumpConfig) -> (State, Vec<Effect>) {
    transition_table(state, event, config)
}

/// Máy trạng thái một cột bơm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PumpFsm {
    state: State,
    config: PumpConfig,
}

impl PumpFsm {
    /// Khởi tạo FSM ở trạng thái `Locked` với cấu hình mặc định (20s nhắc, 60s timeout).
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: State::Locked,
            config: PumpConfig::default(),
        }
    }

    /// Khởi tạo với cấu hình tùy chỉnh.
    #[must_use]
    pub const fn with_config(config: PumpConfig) -> Self {
        Self {
            state: State::Locked,
            config,
        }
    }

    /// Trạng thái hiện tại của cột bơm.
    #[must_use]
    pub const fn state(&self) -> &State {
        &self.state
    }

    /// Khởi động (lúc nối được bộ số): bật điều khiển từ xa (`RemoteOn`), rồi khóa (`AllowOff`), rồi mới nhận việc.
    #[must_use]
    pub fn startup(&mut self) -> Vec<Effect> {
        self.state = State::Connecting;
        vec![Effect::Send(PumpCommand::RemoteOn)]
    }

    /// Tiếp nhận sự kiện và chuyển trạng thái.
    pub fn handle(&mut self, event: Event) -> Vec<Effect> {
        let current_state = std::mem::replace(&mut self.state, State::Locked);
        let (next_state, effects) = transition(current_state, event, &self.config);
        self.state = next_state;
        effects
    }
}

impl Default for PumpFsm {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
