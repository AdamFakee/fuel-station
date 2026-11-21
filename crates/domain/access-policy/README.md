# access-policy

Luật hợp lệ: nhận kết quả tra cứu một người và quyết định chấp nhận hay từ chối.

**Tầng:** Lõi thuần (domain) · **Thư mục:** `crates/domain/access-policy`

## Input

- `Lookup`: kết quả tra cứu từ port `Directory`, gom về 3 trường hợp:
  - `Found(Resolved)`: tìm thấy credential. `Resolved` (ở `station-core`) gồm người hoặc xe (`Person`: loại, trạng thái, hiệu lực),
    mã credential, cách xác thực, trạng thái credential.
  - `NotFound`: không có trong danh mục cục bộ.
  - `Failed`: không đọc được dữ liệu.
- Mốc thời gian hiện tại (`TimeMs`, tham số).

## Output

- `Verdict::Accept(IdentifiedParty)`: đúng kiểu mà `pairing-fsm` nhận ở `Event::Identified`, nên đưa thẳng vào được.
- `Verdict::Reject(RejectReason)`: `Unknown`, `Blocked`, `Expired`, `NotYetValid`, `DirectoryError`, `NotAllowedHere`.

Hàm chính: `check(lookup, now) -> Verdict`.

## Không làm

- Tra cứu dữ liệu (việc của `Directory`).
- Đọc đồng hồ (thời gian là tham số).
- Có luật hạn mức (lượng xăng không giới hạn).
- Quyết định ô tài xế hay ô xe, ghép cặp (việc của `pairing-fsm`).

## Luật

| Tình huống | Kết quả |
|---|---|
| `Lookup::NotFound` | `Reject(Unknown)` |
| `Lookup::Failed` | `Reject(DirectoryError)`: **fail closed**, không chắc thì không cho qua |
| Credential đã thu hồi | `Reject(Blocked)` |
| Người hoặc xe `Blocked` hoặc `Inactive` | `Reject(Blocked)` |
| Chưa tới `valid_from` | `Reject(NotYetValid)` |
| Đã tới hoặc quá `valid_to` | `Reject(Expired)` |
| Không vi phạm luật nào | `Accept` |

**Thứ tự ưu tiên** (khi vi phạm nhiều luật, lý do là của luật đầu tiên, an toàn trước):
credential thu hồi, rồi người bị cấm hoặc ngừng, rồi `NotYetValid`, rồi `Expired`, cuối cùng `NotAllowedHere` (xe có trong danh mục nhưng cloud đánh dấu `allowed_here = false`: không được đổ ở cửa hàng này).

**Hiệu lực là khoảng nửa mở `[valid_from, valid_to)`**: đúng mốc `valid_from` đã hợp lệ, đúng mốc `valid_to` đã hết hạn
(cùng quy ước với cửa sổ của `pairing-fsm`). `None` ở phía nào thì không giới hạn phía đó.

Các luật là các hàm nhỏ tên rõ nghĩa (`credential_rejection`, `status_rejection`, `validity_rejection`, `scope_rejection`) ghép bằng `.or_else(...)`
trong `check_found`: đọc thứ tự ghép là biết thứ tự ưu tiên.

## Phụ thuộc

- Crate trong workspace được phép: `station-core`
- Thư viện ngoài: chỉ `thiserror`, `serde`. Thêm cái khác phải sửa `scripts/deps-rules.json` (cố ý, để phải cân nhắc).
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Test (12 test, đều đạt)

Chấp nhận:
- [x] `accepts_active_person_inside_validity_window`: còn hiệu lực, trong khoảng; `Accept` mang đúng thông tin
- [x] `accepts_when_validity_bounds_are_unlimited`: `None` cả hai phía thì luôn đúng hạn
- [x] `accepts_a_vehicle_and_keeps_its_kind_and_method`: xe cũng được chấp nhận, giữ đúng loại và cách xác thực

Từ chối:
- [x] `rejects_unknown_credential`: không có trong dữ liệu cục bộ
- [x] `rejects_on_directory_error_fail_closed`: không đọc được dữ liệu thì từ chối
- [x] `rejects_blocked_or_inactive_person`: `Blocked` hoặc `Inactive`
- [x] `rejects_revoked_credential`: credential thu hồi, dù người vẫn hợp lệ

Hiệu lực:
- [x] `rejects_expired_and_not_yet_valid_at_exact_boundaries`: kiểm biên 999 / 1 000 / 1 999 / 2 000 ms
- [x] `one_sided_validity_only_limits_that_side`: chỉ một phía có mốc

Thứ tự ưu tiên:
- [x] `blocked_takes_priority_over_expired`
- [x] `revoked_credential_takes_priority_over_expired_person`
- [x] `not_yet_valid_is_reported_before_expired`

## Ghi chú

- **`WrongKind` không được sinh ra ở đây.** `RejectReason::WrongKind` còn nằm trong `station-core` nhưng luật này không dùng nó:
  DB đã chặn xe có mặt hoặc vân tay, và ô tài xế hay xe do `pairing-fsm` điền theo `kind`, nên không còn tình huống "sai loại". Có
  thể bỏ biến thể này khỏi `station-core` nếu không dùng ở đâu khác.
- **Khác README cũ:** `Accept` trả `IdentifiedParty` (không phải `Person`) vì đó là thứ `pairing-fsm` cần. Và không cần nhận
  `Credential` làm đầu vào riêng: thông tin credential đã nằm trong `Resolved`.
- **Quy ước thời gian:** `valid_from` và `valid_to` trong `Person` là `TimeMs` (mili giây). Cột `party.valid_from`, `party.valid_to`
  trong DB lưu **epoch giây**, nên `adapter-sqlite` phải nhân 1000 khi dựng `Person`.
