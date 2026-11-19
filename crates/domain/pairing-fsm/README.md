# pairing-fsm

Máy trạng thái ghép một tài xế và một xe trong cửa sổ thời gian (mặc định 60 giây). Mỗi trụ một bản.

**Tầng:** Lõi thuần (domain)  ·  **Thư mục:** `crates/domain/pairing-fsm`

## Input

- `Event::Identified` (người đã được xác minh, kèm `kind`, thời điểm).
- `Event::Rejected` (lý do từ chối, kèm thời điểm).
- `Event::Tick` (mốc thời gian hiện tại).
- `Event::Reset`.

## Output

- Trạng thái **nằm yên**: `Idle`, `HaveDriver`, `HaveVehicle`.
- `Paired` và `Expired` **không phải trạng thái nằm yên** mà là **kết quả**, thể hiện bằng Effect. Sau đó máy tự về `Idle`,
  không cần ai gửi `Reset`.
- `Vec<Effect>`: `Authorize(driver, vehicle)`, `Announce(reason)`, `SessionExpired { waiting }` (kèm bên đã chờ, để ghi nhật ký `pair_expired`).

## Không làm

- Gọi I/O, đọc đồng hồ, sleep.
- Tự tra cứu người (việc của port `Directory`).
- Biết cột bơm hay máy chấm công.

## Cách đọc code (`src/lib.rs`)

`transition` làm **hai bước**, mỗi bước một hàm tên rõ nghĩa:

1. `expire_stale_session`: bỏ phiên đang chờ nếu đã quá cửa sổ (sinh `SessionExpired`).
2. `transition_table`: **bảng chuyển trạng thái**, một `match` phẳng trên `(trạng thái, sự kiện)`. **15 nhánh = 3 trạng thái × 5 loại
   sự kiện** (tài xế, xe, bị từ chối, `Tick`, `Reset`). **Mỗi nhánh là một luật**, có comment dạng `Idle --tài xế--> HaveDriver`.
   Không có `if` và không có `_ =>`: thêm trạng thái hoặc sự kiện mới thì trình biên dịch chỉ ra đúng nhánh còn thiếu
   (đã thử: bỏ một nhánh thì báo `(State::HaveVehicle { .. }, Input::Reset) not covered`).

Muốn biết hệ thống làm gì khi gặp một tình huống: tìm dòng comment tương ứng trong `transition_table`.

## Quy tắc đã chốt

| Quy tắc | Nội dung |
|---|---|
| **Cửa sổ kiểm trên MỌI sự kiện có thời điểm** | `Identified`, `Rejected`, `Tick` đều kiểm phiên đang chờ **trước** khi xử lý. Quá cửa sổ thì bỏ phiên cũ (`SessionExpired`) rồi xử lý sự kiện trên máy sạch. FSM **không phụ thuộc nhịp Tick**: một xe tới 10 phút sau tài xế không bao giờ được ghép với tài xế đó |
| Ranh giới | đúng bằng cửa sổ (60 000 ms) là **đã hết hạn**; 59 999 ms vẫn còn hiệu lực |
| Ô được điền theo `kind` | tài xế bằng mặt, vân tay hay thẻ đều vào ô tài xế; xe vào ô xe |
| Cùng loại tới lần hai | **thay thế** người trước và **làm mới** mốc thời gian (cả cửa sổ chờ) |
| Đủ cặp | sinh `Authorize` đúng một lần rồi **về `Idle` ngay**. Lượt kế tiếp bắt đầu được ngay, không cần `Reset` |
| `Rejected` | giữ nguyên phiên (nếu còn hiệu lực), chỉ sinh `Announce` |
| `Reset` | về `Idle`, không sinh Effect |
| Thứ tự Effect | `SessionExpired` (nếu có) luôn đứng **trước** Effect của chính sự kiện đang xử lý |
| **Một đồng hồ duy nhất** | mọi `TimeMs` (`at` của sự kiện, mốc `Tick`) là **đồng hồ của ta** (port `Clock`). Không đưa giờ ghi trên event của máy chấm công vào đây |
| **Sự kiện đưa vào theo thứ tự thời gian** | người gọi giữ ràng buộc này. Sự kiện có `at` sớm hơn lúc bắt đầu phiên không bị coi là quá hạn (khoảng cách tính bằng 0), nên `adapter-hikvision` không được đưa event cũ vào như event mới |
| Cửa sổ 0 | `with_window(0)` được nâng lên **1 ms**. Cửa sổ 0 làm phiên hết hạn ngay trước khi người kế tiếp kịp ghép |

## Chuyển trạng thái

Đã loại phiên quá hạn trước khi áp bảng này.

| Đang ở | `Identified` (tài xế) | `Identified` (xe) | `Rejected` | `Tick` | `Reset` |
|---|---|---|---|---|---|
| `Idle` | `HaveDriver` | `HaveVehicle` | `Idle`, `Announce` | `Idle` | `Idle` |
| `HaveDriver` | thay tài xế, làm mới `since` | `Idle` + `Authorize` | giữ, `Announce` | giữ | `Idle` |
| `HaveVehicle` | `Idle` + `Authorize` | thay xe, làm mới `since` | giữ, `Announce` | giữ | `Idle` |

## Phụ thuộc

- Crate trong workspace được phép: `station-core`
- Thư viện ngoài: chỉ `thiserror`, `serde`. Thêm cái khác phải sửa `scripts/deps-rules.json` (cố ý, để phải cân nhắc).
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Test (19 test, đều đạt)

Ghép cặp:
- [x] `pairs_when_driver_then_vehicle_within_window`: tài xế rồi xe trong 60 s thì sinh Authorize, về Idle
- [x] `pairs_when_vehicle_then_driver_within_window`: xe rồi tài xế cũng ghép được
- [x] `driver_by_face_fingerprint_or_card_all_fill_driver_slot`: ô được điền theo `kind`, không theo cách xác thực

Cửa sổ thời gian:
- [x] `expires_when_window_passes_without_pair`: tài xế chờ quá 60 s thì hết hạn, xóa phiên (kiểm biên 59 999 / 60 000)
- [x] `expires_when_vehicle_waits_too_long_for_driver`: xe chờ quá 60 s cũng hết hạn
- [x] `stale_event_without_tick_does_not_pair_and_starts_a_new_session`: **hồi quy**: xe tới 10 phút sau, không có Tick, không được ghép
- [x] `identified_event_is_stale_exactly_at_the_window_boundary`: sự kiện ở 59 999 ms ghép, ở 60 000 ms thì không
- [x] `rejected_after_window_expires_session_before_announcing`: `Rejected` tới sau hạn dọn phiên cũ trước, rồi mới báo
- [x] `custom_window_is_respected`: cửa sổ tùy chỉnh
- [x] `zero_window_is_raised_to_one_ms_so_pairing_still_works`: cửa sổ 0 được nâng lên 1 ms, ghép cùng một mili giây vẫn được
- [x] `event_older_than_session_start_is_not_treated_as_stale`: ghi lại ràng buộc "đưa sự kiện theo thứ tự thời gian"

Từ chối:
- [x] `rejected_event_keeps_state_and_announces`: Rejected không đổi phiên, sinh Effect báo
- [x] `rejected_while_idle_announces_and_stays_idle`: bị từ chối khi chưa có ai chờ vẫn báo

Cùng loại tới lần hai:
- [x] `second_party_of_same_kind_follows_slot_rule`: thay thế người trước
- [x] `replacing_party_refreshes_the_window`: thay thế làm mới cả cửa sổ chờ

Reset và Authorize đúng một lần:
- [x] `reset_clears_pending_session`
- [x] `reset_while_idle_does_nothing`
- [x] `paired_emits_authorize_exactly_once`: không sinh thêm Authorize; người mới chỉ mở phiên mới
- [x] `next_pair_works_right_after_a_pair_without_reset`: lượt kế tiếp ghép được ngay mà không cần `Reset`

## Ghi chú

- Chạy **một bản cho mỗi trụ** (mỗi trụ một máy chấm công, cửa sổ 60 giây tính riêng). Tài xế và xe **không gắn với trụ**: bơm ở trụ nào cũng được, trụ chỉ ghi lại trong phiên để thống kê.
- `transition` và `PairingFsm::handle` đều có `#[must_use]`: bỏ quên danh sách Effect (đặc biệt `Authorize`) là lỗi biên dịch cảnh báo.
- `Effect::Authorize` chỉ mang mã (`IdentifiedParty`), không mang tên. `edge-service` tra tên khi ghi `fuel_session` (ảnh chụp tên).
- Khi pump-fsm đang bận, một lượt ghép mới vẫn có thể sinh `Authorize`; việc từ chối "cột bơm đang bận" là của `pump-fsm`, không phải của crate này.
