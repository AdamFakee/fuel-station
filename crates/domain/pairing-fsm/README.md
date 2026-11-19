# pairing-fsm

Máy trạng thái ghép một tài xế và một xe trong cửa sổ thời gian (mặc định 60 giây). Mỗi trụ một bản.

**Tầng:** Lõi thuần (domain)  ·  **Thư mục:** `crates/domain/pairing-fsm`

## Input

- `Event::Identified` (người đã được xác minh, kèm `kind`, thời điểm).
- `Event::Rejected` (lý do từ chối).
- `Event::Tick` (mốc thời gian hiện tại).
- `Event::Reset`.

## Output

- Trạng thái mới: `Idle`, `HaveDriver`, `HaveVehicle`, `Paired`, `Expired`.
- `Vec<Effect>`: `Authorize(driver, vehicle)`, `Announce(Rejected)`, ghi log.

## Không làm

- Gọi I/O, đọc đồng hồ, sleep.
- Tự tra cứu người (việc của port `Directory`).
- Biết cột bơm hay máy chấm công.

## Phụ thuộc

- Crate trong workspace được phép: `station-core`
- Thư viện ngoài: chỉ `thiserror`, `serde`. Thêm cái khác phải sửa `scripts/deps-rules.json` (cố ý, để phải cân nhắc).
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Test cần có

Đã có chỗ trong `src/tests.rs`, đánh dấu `#[ignore]`. Viết xong thì bỏ `ignore`.

- [ ] `pairs_when_driver_then_vehicle_within_window`: tài xế rồi xe trong 60 s thì sinh Authorize
- [ ] `pairs_when_vehicle_then_driver_within_window`: xe rồi tài xế cũng ghép được
- [ ] `driver_by_face_fingerprint_or_card_all_fill_driver_slot`: ô được điền theo Person.kind, không theo cách xác thực
- [ ] `expires_when_window_passes_without_pair`: quá 60 s chưa đủ cặp thì Expired và xóa phiên
- [ ] `rejected_event_keeps_state_and_announces`: Rejected không đổi trạng thái, sinh Effect báo từ chối
- [ ] `second_party_of_same_kind_follows_slot_rule`: quy tắc khi người cùng loại tới lần hai (xem README, cần bạn quyết)
- [ ] `reset_clears_pending_session`: Reset đưa về Idle
- [ ] `paired_emits_authorize_exactly_once`: Paired chỉ sinh Authorize một lần

## Ghi chú

- **Cần quyết:** người cùng loại tới lần hai (hai tài xế liên tiếp) thì thay thế, bỏ qua, hay báo lỗi?
- Chạy **một bản cho mỗi trụ** (mỗi trụ một máy chấm công, cửa sổ 60 giây tính riêng). Tài xế và xe **không gắn với trụ**: bơm ở trụ nào cũng được, trụ chỉ ghi lại trong phiên để thống kê.
