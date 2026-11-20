# sync-planner

Hàm thuần: từ các bản ghi cần đẩy, sinh danh sách lệnh xuống máy chấm công theo đúng thứ tự.

**Tầng:** Lõi thuần (domain)  ·  **Thư mục:** `crates/domain/sync-planner`

## Input

- `CatalogItem`: một mục của danh mục cục bộ: `Record` (`Person`, `Card`, `Face`), `Action` (`Upsert` hoặc `Delete`), phiên bản mong muốn.
- `TerminalProgress`: mỗi máy chấm công đã có những bản ghi nào ở phiên bản nào (`PushedRecord`). Máy mới thì rỗng.

Mọi mục đều được lập kế hoạch cho mọi máy (tài xế và xe không gắn với trụ).

## Output

- `plan(catalog, terminals) -> Vec<TerminalOp>`: lệnh gồm máy nhận, hành động, bản ghi, phiên bản mà lệnh đưa máy tới.
- Thứ tự trong mỗi máy: thêm người, thẻ, mặt; rồi xóa mặt, thẻ, người. Các máy đi lần lượt.

## Không làm

- Gọi máy chấm công.
- Đọc DB.
- Giữ trạng thái giữa các lần gọi.

## Phụ thuộc

- Crate trong workspace được phép: `station-core`
- Thư viện ngoài: chỉ `thiserror`, `serde`. Thêm cái khác phải sửa `scripts/deps-rules.json` (cố ý, để phải cân nhắc).
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Luật chọn lệnh

| Hành động | Máy đang có | Lệnh |
|---|---|---|
| `Upsert` | chưa có | gửi |
| `Upsert` | phiên bản thấp hơn mong muốn | gửi |
| `Upsert` | phiên bản bằng hoặc cao hơn | bỏ qua (không đẩy lùi) |
| `Delete` | chưa từng có | bỏ qua (không có gì để xóa) |
| `Delete` | phiên bản thấp hơn mong muốn | gửi |
| `Delete` | phiên bản bằng (đã xóa rồi) | bỏ qua |

## Test (13 test, đều đạt)

- [x] `adds_person_before_card_before_face`, `deletes_card_and_face_before_person`, `upserts_run_before_deletes_in_the_same_plan`: thứ tự
- [x] `skips_items_already_pushed_at_desired_version`, `never_pushes_an_older_version_over_a_newer_one`,
  `does_not_delete_what_is_already_gone_or_never_pushed`, `replanning_after_everything_is_pushed_gives_nothing`: chọn lệnh theo phiên bản
- [x] `revoked_card_yields_only_delete_card`: thu hồi thẻ chỉ xóa thẻ, không xóa người
- [x] `same_input_gives_same_plan`: cùng đầu vào cho cùng kế hoạch
- [x] `every_party_is_planned_for_every_terminal`, `new_terminal_gets_full_catalog`, `plans_each_terminal_in_order_one_after_another`: nhiều máy
- [x] `nothing_to_plan_without_terminals_or_catalog`

## Ghi chú

- Máy chấm công cần thêm người trước rồi mới thêm thẻ và mặt (theo tài liệu ISAPI).
- **Xóa mục máy chưa từng có thì bỏ qua**: máy mới không phải nhận hàng loạt lệnh xóa thẻ đã thu hồi từ lâu. Thẻ vẫn bị chặn ngay
  vì `Directory` cục bộ là nguồn sự thật (xem `docs/07-local-data.md` mục 2.3), dù máy có giữ thẻ đó hay không.
- **Chưa có vân tay**: cách đẩy mẫu vân tay qua ISAPI chưa kiểm chứng (`docs/07-local-data.md`). Khi cần thì thêm `Record::Fingerprint`
  và hai nhánh trong `phase`: trình biên dịch sẽ chỉ ra mọi chỗ phải sửa.
- Phiên bản là `u64`; `adapter-sqlite` đổi từ `INTEGER` của SQLite.
