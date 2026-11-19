# adapter-cloud-http

Nói chuyện với cloud: kéo thay đổi danh mục và đẩy outbox. Cài `MasterDataSource` và `CloudSink`.

**Tầng:** Adapter  ·  **Thư mục:** `crates/adapters/adapter-cloud-http`

## Input

- `pull(since cursor)` từ `MasterDataSource`.
- Envelope từ `CloudSink.publish`.

## Output

- Danh sách `Change` có version (party, credential, ảnh, thu hồi).
- Kết quả gửi: thành công, thử lại được, hoặc từ chối hẳn.

## Không làm

- Ghi DB.
- Gọi máy chấm công.
- Giữ trạng thái đồng bộ (việc của `sync-fsm`).

## Phụ thuộc

- Crate trong workspace được phép: `station-core`, `station-ports`
- Dev-dependency: `station-testkit`
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Cấu trúc `src/`

| Module | Việc |
|---|---|
| `auth` | Xác thực với cloud (token, TLS). |
| `master_data_source` | Cài `MasterDataSource`: gọi API lấy thay đổi, dịch sang `Change`. |
| `cloud_sink` | Cài `CloudSink`: gửi envelope kèm `idempotency_key`. |

## Test cần có

Đã có chỗ trong `src/tests.rs`, đánh dấu `#[ignore]`. Viết xong thì bỏ `ignore`.

- [ ] `parses_changes_response_into_typed_changes`: JSON -> Change
- [ ] `parses_topology_changes_pump_sensor_terminal`: JSON cấu hình trạm -> Change (trụ, cảm biến, máy chấm công kèm mật khẩu)
- [ ] `publish_sends_idempotency_key_header`: chống trùng phía nhận
- [ ] `classifies_5xx_and_timeouts_as_retryable`: lỗi tạm thời thì thử lại
- [ ] `classifies_4xx_as_rejected_not_retryable`: lỗi do dữ liệu thì không thử lại

## Ghi chú

- Giao thức tới cloud chưa chốt (HTTP hay MQTT). README này giả định HTTP.
