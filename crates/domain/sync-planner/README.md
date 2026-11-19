# sync-planner

Hàm thuần: từ các bản ghi cần đẩy, sinh danh sách lệnh xuống máy chấm công theo đúng thứ tự.

**Tầng:** Lõi thuần (domain)  ·  **Thư mục:** `crates/domain/sync-planner`

## Input

- Danh sách bản ghi cần đẩy: loại (người, thẻ, mặt), phiên bản mong muốn, phiên bản đã đẩy, hành động (upsert hoặc xóa).
- Danh sách máy chấm công cần đẩy tới (mọi bản ghi đều đẩy xuống mọi máy, vì tài xế và xe không gắn với trụ).

## Output

- `Vec<TerminalOp>` theo thứ tự: thêm người, rồi thẻ, rồi mặt; xóa thì ngược lại.

## Không làm

- Gọi máy chấm công.
- Đọc DB.
- Giữ trạng thái giữa các lần gọi.

## Phụ thuộc

- Crate trong workspace được phép: `station-core`
- Thư viện ngoài: chỉ `thiserror`, `serde`. Thêm cái khác phải sửa `scripts/deps-rules.json` (cố ý, để phải cân nhắc).
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Test cần có

Đã có chỗ trong `src/tests.rs`, đánh dấu `#[ignore]`. Viết xong thì bỏ `ignore`.

- [ ] `adds_person_before_card_before_face`: thứ tự thêm
- [ ] `deletes_card_and_face_before_person`: thứ tự xóa ngược lại
- [ ] `skips_items_already_pushed_at_desired_version`: đã đẩy đủ version thì bỏ qua
- [ ] `revoked_card_yields_only_delete_card`: thu hồi thẻ chỉ sinh lệnh xóa thẻ, không xóa người
- [ ] `same_input_gives_same_plan`: cùng đầu vào cho cùng kế hoạch (idempotent)
- [ ] `every_party_is_planned_for_every_terminal`: tài xế và xe không gắn trụ: mỗi bản ghi được đẩy xuống đủ mọi máy chấm công
- [ ] `new_terminal_gets_full_catalog`: máy chấm công mới thì đẩy TOÀN BỘ danh mục, không chỉ thay đổi mới

## Ghi chú

- Máy chấm công cần thêm người trước rồi mới thêm thẻ và mặt (theo tài liệu ISAPI).
