# sync-planner

Hàm thuần cho việc đồng bộ danh mục xuống máy chấm công: **MỘT THAO TÁC CHO MỖI NGƯỜI**, so bằng **dấu vân tay** trạng thái mong muốn.

**Tầng:** Lõi thuần (domain)  ·  **Thư mục:** `crates/domain/sync-planner`

## Input

- `station_core::TerminalPerson`: trạng thái MONG MUỐN của một người trên máy, đọc từ danh mục cục bộ (`edge.db`): trạng thái, mã nhân viên, tên,
  hiệu lực, các số thẻ NFC đang hoạt động, mặt đang hoạt động (mã credential, phiên bản credential, phiên bản ảnh; không có ảnh).
- `TerminalProgress`: mỗi máy chấm công đã được đẩy dấu vân tay nào cho từng người (`PushedPerson`). Máy mới thì rỗng.

## Output

- `person_fingerprint(&TerminalPerson) -> String`: dấu vân tay (FNV-1a 64 bit trên chuỗi chuẩn hóa, 16 ký tự hex).
- `person_steps(&TerminalPerson) -> Vec<PersonStep>`: chuỗi bước đưa MỘT người về đúng trạng thái đó trên một máy.
- `plan(&[DesiredPerson], &[TerminalProgress]) -> Vec<PersonPush>`: người nào cần đẩy cho máy nào (dấu vân tay mong muốn khác dấu vân tay đã đẩy,
  hoặc máy chưa có). `needs_push(desired, pushed)` là điều kiện cho một cặp.

## Không làm

- Gọi máy chấm công.
- Đọc DB.
- Giữ trạng thái giữa các lần gọi.
- Tải ảnh mặt (bước `UpsertFace` chỉ nói credential nào; người gọi tìm ảnh).

## Phụ thuộc

- Crate trong workspace được phép: `station-core`
- Thư viện ngoài: chỉ `thiserror`, `serde`. Thêm cái khác phải sửa `scripts/deps-rules.json` (cố ý, để phải cân nhắc).
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Vì sao một người một thao tác

Máy chấm công khóa **thẻ theo số thẻ** và **mặt theo mã nhân viên**. Cách cũ đẩy từng bản ghi (người, thẻ, mặt) theo chênh lệch `pushed_version`, nên lệnh
"thêm" của bản ghi này có thể va vào lệnh "xóa" của bản ghi kia trên cùng một khóa, và lệnh chạy sau xóa mất kết quả của lệnh chạy trước:

| Tình huống | Lỗi của cách cũ | Bây giờ |
|---|---|---|
| Thu hồi thẻ rồi cấp lại ĐÚNG số thẻ đó | `DeleteCard` (theo số thẻ) chạy sau `UpsertCard` xóa luôn thẻ mới | xóa hết thẻ của người TRƯỚC khi thêm lại |
| Đổi ảnh mặt | `DeleteFace` (theo mã nhân viên) của mặt cũ chạy sau `UpsertFace` xóa luôn ảnh mới | mỗi người đúng MỘT lệnh mặt (thêm hoặc xóa) |
| Cấm rồi bỏ cấm | máy đã xóa người, nhưng `pushed_version` của thẻ, mặt bằng bản mong muốn nên không đẩy lại | so dấu vân tay: trạng thái bị cấm và hoạt động có dấu vân tay khác nhau |
| Thu hồi mặt mà DB chưa từng ghi nhận đẩy | bị bỏ qua | người hoạt động không có mặt luôn nhận `DeleteFace` |

## Chuỗi lệnh của một người (`person_steps`)

| Người | Chuỗi |
|---|---|
| Không hoạt động (bị cấm, ngưng) | `DeletePerson` (máy xóa luôn thẻ và mặt) |
| Hoạt động | `UpsertPerson`, `DeleteAllCards`, `UpsertCard` cho từng số thẻ đang hoạt động (đã sắp, bỏ trùng), rồi `UpsertFace` (có mặt đang hoạt động) hoặc `DeleteFace` (không có) |

Thực hiện đủ theo thứ tự. Thất bại giữa chừng thì làm lại từ đầu (mọi bước đều làm lại nhiều lần không hại). **Không có lệnh xóa nào chạy sau lệnh thêm
của cùng khóa**: đó là cách loại các lỗi ở trên từ cấu trúc, không bằng ngoại lệ.

**Thẻ chuyển từ người A sang người B** (cùng số thẻ): B nhận `UpsertCard` (máy đổi chủ thẻ sang B), A xóa hết thẻ của chính A. Hai người được xử lý
theo thứ tự nào cũng ra đúng: B trước thì thẻ đã sang B nên `DeleteAllCards` của A không chạm tới; A trước thì A xóa thẻ rồi B thêm. Có test cho cả hai thứ tự
(`flow_8_revoke_card.rs`).

## Dấu vân tay (`person_fingerprint`)

Băm của chuỗi chuẩn hóa gồm: trạng thái (`active`, `blocked`, `inactive`), mã nhân viên; và với người **hoạt động**: tên, hiệu lực từ, hiệu lực đến, **tập** số thẻ
(sắp xếp, nên thứ tự không ảnh hưởng), mặt (mã credential, phiên bản credential, phiên bản ảnh; không băm ảnh). Người không hoạt động chỉ băm trạng thái và mã
(tên, thẻ, mặt không còn quan trọng vì chỉ xóa khỏi máy). Mỗi trường có nhãn và độ dài nên không thể nhầm ("ab","c" khác "a","bc").
Đổi cách chuẩn hóa thì tăng `CANONICAL_VERSION`: mọi người được đẩy lại một lần.

`edge-service` ghi dấu vân tay đã đẩy thành công vào `terminal_sync.pushed_fingerprint`. Chu kỳ đẩy: tính dấu vân tay mong muốn từ DB; khác dấu vân tay
đã đẩy (hoặc chưa có) thì đẩy cả chuỗi lệnh, giống thì chỉ đánh dấu xong. Máy mới thêm: không ai có dấu vân tay nên nhận toàn bộ.

## Thêm một kiểu nhận diện mới (ví dụ vân tay)

Chỉ ba việc, **không** cần loại dòng đồng bộ mới, luật thứ tự hay luật xóa riêng:

1. Thêm trường vào `station_core::TerminalPerson` (ví dụ `fingerprints: Vec<...>`) và chỗ đọc nó ở `adapter-sqlite` (`PartyRepo::person_state`); credential đổi
   thì `apply_credential` đã đặt dòng của người về `pending`, chỉ cần bỏ nhánh `Method::Fingerprint => {}`.
2. Đưa nó vào phần băm: hàm `canonical` trong `src/lib.rs` (chỗ có chú thích `THÊM KIỂU NHẬN DIỆN MỚI`). Thêm test "đổi X thì dấu vân tay đổi".
3. Thêm bước vào `person_steps` (chỗ có chú thích `THÊM KIỂU NHẬN DIỆN MỚI`) và một biến thể vào `PersonStep`. Nếu máy khóa kiểu mới theo khóa riêng thì
   bước "xóa hết của người" đặt TRƯỚC các bước thêm (như thẻ). Rồi thêm `TerminalCommand` tương ứng ở `station-ports` và `adapter-hikvision`, và một nhánh
   trong `command_of` của `edge-service/src/sync_task.rs`.

Hiện `Method::Fingerprint` **chưa đồng bộ được** (cách đẩy mẫu vân tay qua ISAPI chưa kiểm chứng; xem `docs/07-local-data.md`): credential vân tay được lưu nhưng
không vào trạng thái mong muốn và không đặt người về `pending`.

## Test (21 test, đều đạt)

- [x] `an_active_person_is_reset_in_a_fixed_order_person_cards_face`, `a_blocked_or_inactive_person_is_only_deleted`,
  `a_person_without_a_face_gets_delete_face_and_with_one_never_does`, `a_person_without_cards_still_clears_the_cards_on_the_terminal`,
  `no_delete_step_ever_comes_after_an_upsert_step_that_could_share_its_key`, `validity_is_carried_in_the_person_step`, `duplicate_card_numbers_are_added_once`: chuỗi lệnh
- [x] `the_fingerprint_is_stable_and_has_sixteen_hex_digits`, `the_card_order_does_not_change_the_fingerprint`,
  `every_field_the_terminal_cares_about_changes_the_fingerprint`, `blocking_then_unblocking_gives_back_the_active_fingerprint`,
  `only_status_and_code_matter_for_a_person_who_is_not_active`, `fields_cannot_be_confused_by_moving_characters_between_them`: dấu vân tay
- [x] `a_new_terminal_gets_every_person`, `a_person_is_pushed_only_when_the_fingerprint_differs`, `replanning_after_everything_is_pushed_gives_nothing`,
  `each_terminal_is_judged_on_its_own_progress`, `terminals_are_planned_one_after_another_in_input_order`, `same_input_gives_same_plan`,
  `nothing_to_plan_without_terminals_or_people`, `never_pushed_always_needs_a_push`: người nào cần đẩy cho máy nào

## Ghi chú

- Máy chấm công cần có người trước rồi mới nhận thẻ và mặt (theo tài liệu ISAPI): `UpsertPerson` luôn là bước đầu.
- `DeleteAllCards` theo tài liệu ISAPI Person-Based Access Control, mục A.40 (`CardInfo/SetUp`, đặt `employeeNo` và `deleteCard: true`): máy trả thành công
  dù người không tồn tại hoặc không có thẻ. **Chưa thử trên máy thật.**
- Phiên bản là `u64`; `adapter-sqlite` đổi từ `INTEGER` của SQLite.
