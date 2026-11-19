# access-policy

Luật hợp lệ: nhận kết quả tra cứu một người và quyết định chấp nhận hay từ chối.

**Tầng:** Lõi thuần (domain)  ·  **Thư mục:** `crates/domain/access-policy`

## Input

- Kết quả tra cứu từ `Directory`: `Person` hoặc `Unknown` hoặc lỗi.
- `Credential` đã nhận (cách xác thực, mã số).
- Mốc thời gian hiện tại.

## Output

- `Verdict::Accept(Person)`.
- `Verdict::Reject(reason)`: `Unknown`, `Blocked`, `Expired`, `NotYetValid`, `DirectoryError`.

## Không làm

- Tra cứu dữ liệu (việc của `Directory`).
- Đọc đồng hồ (thời gian là tham số).
- Có luật hạn mức (lượng xăng không giới hạn).

## Phụ thuộc

- Crate trong workspace được phép: `station-core`
- Thư viện ngoài: chỉ `thiserror`, `serde`. Thêm cái khác phải sửa `scripts/deps-rules.json` (cố ý, để phải cân nhắc).
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Test cần có

Đã có chỗ trong `src/tests.rs`, đánh dấu `#[ignore]`. Viết xong thì bỏ `ignore`.

- [ ] `accepts_active_person_inside_validity_window`: còn hiệu lực, trong khoảng valid_from..valid_to
- [ ] `rejects_unknown_credential`: không có trong dữ liệu cục bộ
- [ ] `rejects_blocked_or_inactive_person`: status blocked hoặc inactive
- [ ] `rejects_revoked_credential`: credential đã thu hồi
- [ ] `rejects_expired_and_not_yet_valid_at_exact_boundaries`: kiểm biên đúng mili giây
- [ ] `rejects_on_directory_error_fail_closed`: không đọc được dữ liệu thì từ chối, không cho qua

## Ghi chú

- **Cần quyết:** `WrongKind` (có trong `docs/07-local-data.md`) còn cần không? DB đã chặn xe có mặt/vân tay, nên có thể bỏ.
