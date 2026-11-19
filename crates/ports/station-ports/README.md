# station-ports

Các hợp đồng (trait) giữa lõi và thế giới ngoài. Chỉ khai báo, không có cài đặt.

**Tầng:** Port (trait)  ·  **Thư mục:** `crates/ports/station-ports`

## Input

- Không có.

## Output

- 12 port, mỗi port một module: xem bảng bên dưới.

## Không làm

- Có cài đặt (đó là việc của adapter).
- Phụ thuộc adapter hay FSM.
- Quyết định kiểu bất đồng bộ (xem câu hỏi mở).

## Phụ thuộc

- Crate trong workspace được phép: `station-core`
- Thư viện ngoài: chỉ `thiserror`, `serde`. Thêm cái khác phải sửa `scripts/deps-rules.json` (cố ý, để phải cân nhắc).
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Cấu trúc `src/`

| Module | Việc |
|---|---|
| `identity_source` | `IdentitySource`: luồng `Credential` (cách xác thực + mã số). KHÔNG báo vai trò. |
| `directory` | `Directory`: tra `Credential` -> `Resolved` (người hoặc xe kèm thông tin credential) | không tìm thấy. Chỉ đọc. |
| `pump_driver` | `PumpDriver`: gửi lệnh (`RemoteOn`, `AllowOn`, `SetLimit`, `Read`), nhận `Reply` có kiểu. |
| `announcer` | `Announcer`: phát thông báo cho tài xế. Lỗi chỉ ghi log, không ảnh hưởng điều khiển bơm. |
| `clock` | `Clock`: `now() -> TimeMs`. Lõi không gọi `Instant::now`. |
| `sales_store` | `SalesStore`: lưu giao dịch VÀ ghi outbox trong một giao dịch của adapter. |
| `audit_log` | `AuditLog`: thêm dòng nhật ký xác thực (chỉ thêm). |
| `outbox_queue` | `OutboxQueue`: lấy dòng đến hạn, đánh dấu đã gửi hoặc lỗi. |
| `cloud_sink` | `CloudSink`: gửi envelope đi (cloud). |
| `master_data_source` | `MasterDataSource`: kéo thay đổi từ server kể từ cursor. `Change` gồm tài xế, xe, thẻ, ảnh mặt VÀ cấu hình trạm (trụ, cảm biến, máy chấm công). |
| `party_repo` | `PartyRepo`: ghi danh mục và cấu hình trạm cục bộ (áp thay đổi, cursor, trạng thái đồng bộ). Server là nơi DUY NHẤT sửa, đây là đường ghi duy nhất vào các bảng đó. |
| `terminal_admin` | `TerminalAdmin`: thêm, sửa, xóa người, thẻ, mặt trên máy chấm công. |

## Ghi chú

- **Câu hỏi mở:** trait đồng bộ (`fn`) hay bất đồng bộ (`async fn`, Rust đã hỗ trợ trong trait)? Quyết định này ảnh hưởng mọi adapter và `edge-service`. Nếu chọn async, cần cho phép thư viện đi kèm trong `scripts/deps-rules.json`.
- Mọi hàm của port nên trả `PortResult<T>` (từ `station-core`).
