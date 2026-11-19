# adapter-montech-serial

Gửi và nhận khung RS-485 với bộ số Montech qua cổng serial. Cài port `PumpDriver`.

**Tầng:** Adapter  ·  **Thư mục:** `crates/adapters/adapter-montech-serial`

## Input

- `Command` có kiểu từ port `PumpDriver`: `RemoteOn`, `AllowOn`, `SetLimit`, `Read`.
- Cấu hình cảm biến (từ server): cổng COM (riêng cho mỗi trụ, cố định), baud, serial (dùng để đóng khung lệnh).

## Output

- `Reply` có kiểu: `Ack`, `Status`.
- Lỗi có kiểu qua `PortError`: `Timeout`, `Rejected`, `InvalidData`.

## Không làm

- Biết "khi nào nên mở khóa" (chỉ làm theo lệnh).
- Gọi adapter khác.
- Tự quyết thử lại (việc của lõi).

## Phụ thuộc

- Crate trong workspace được phép: `station-core`, `station-ports`, `montech-codec`
- Dev-dependency: `station-testkit`
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Cấu trúc `src/`

| Module | Việc |
|---|---|
| `transport` | Mở cổng serial 9600 8N1, gửi byte, đọc byte có timeout. |
| `echo` | Phát hiện và bỏ phần echo của bộ chuyển USB-RS485. |
| `driver` | Cài `PumpDriver`: mã hóa lệnh bằng `montech-codec`, chỉ nhận phản hồi khớp serial, lệnh, epoch. |

## Test cần có

Đã có chỗ trong `src/tests.rs`, đánh dấu `#[ignore]`. Viết xong thì bỏ `ignore`.

- [ ] `strips_echo_of_own_request_before_decoding`: khung echo giống hệt khung gửi thì bỏ
- [ ] `ignores_replies_with_other_serial_command_or_epoch`: phản hồi lạc thì bỏ qua
- [ ] `returns_timeout_error_when_no_valid_reply`: không có phản hồi hợp lệ thì PortError Timeout
- [ ] `maps_nonzero_ack_status_to_rejected`: status khác 0 thì Rejected
- [ ] `hardware_read_status_returns_online_pump`: cần thiết bị thật

## Ghi chú

- Dùng `SimPump` trong `station-testkit` để test không cần phần cứng.
