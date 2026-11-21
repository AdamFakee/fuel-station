# adapter-cloud-http

Nói chuyện với cloud: kéo thay đổi danh mục và đẩy outbox. Cài `MasterDataSource` và `CloudSink`.

**Hiện trạng:** có hai bản. **Bản HTTP thật** (`HttpMasterData`, `HttpCloudSink`) nói chuyện với backend Go qua Edge API (`/edge/v1`, khóa API ở header `X-Api-Key`): kéo `catalog/changes`, tải ảnh mặt, đẩy phiên đổ (`sale.completed`, `session.closed`) và báo còn sống (`heartbeat`). **Bản giả** (`MockMasterData`, `MockCloudSink`, `FileMasterData`) vẫn giữ cho test và dev không cần server. Bật bản thật bằng `cloud = http` trong `edge.conf`.

**Tầng:** Adapter  ·  **Thư mục:** `crates/adapters/adapter-cloud-http`

## Input

- `pull(since cursor)` từ `MasterDataSource`.
- Envelope từ `CloudSink.publish`.

## Output

- Lô `Change` có version: cấu hình trạm (trụ, cảm biến, máy chấm công), người và xe, credential (thẻ, mặt, vân tay), ảnh mặt.
- Kết quả gửi: thành công, thử lại được (`Unavailable`, `Timeout`), hoặc từ chối hẳn (`Rejected`).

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
| `mock_data` | Sinh dữ liệu giả **xác định**: `MockConfig`, `initial_changes`, `update_wave`. |
| `master_data_source` | `MockMasterData` cài `MasterDataSource` trên một nhật ký thay đổi trong bộ nhớ; cursor là vị trí trong nhật ký; có `publish` để nối thêm thay đổi. |
| `catalog` | Kiểu của **tệp catalog JSON** (`Catalog`, `PumpEntry`, `PersonEntry`, `CredentialEntry`...): `validate()` kiểm tra mã duy nhất, `version` từ 1, xe chỉ có thẻ, mã nhân viên chữ và số tối đa 32; `to_changes()` đổi thành `Change` đúng thứ tự (trụ, cảm biến, máy, người, thẻ, mặt). |
| `file_source` | `FileMasterData` cài `MasterDataSource` bằng tệp catalog (thay server khi dev): cursor là `revision` của tệp; cùng cursor thì lô rỗng, khác thì trả toàn bộ; tệp chưa có là `Unavailable`, tệp hỏng là `InvalidData`. Công cụ `tools/dev-console` sửa tệp này. |
| `cloud_sink` | `MockCloudSink` cài `CloudSink`: nhớ envelope, loại trùng theo `id`, giả lập lỗi bằng `fail_next`. |
| `http_common` | Cấu hình nối server, phân loại lỗi (5xx và mất mạng thử lại được, 4xx từ chối hẳn), mã số ổn định từ uuid (`stable_id`), đổi thời gian RFC 3339. |
| `http_source` | `HttpMasterData`: kéo `GET /edge/v1/catalog/changes` rồi đổi sang `Change`. Số trụ là `edge_pump_id` của server; id người và thẻ suy ra từ uuid; ảnh mặt tải về thành `FaceSource::Bytes`. Thay đổi không có dữ liệu là của trạm khác nên bỏ qua; lô được sắp trụ, cảm biến, máy, người, thẻ, mặt. |
| `http_sink` | `HttpCloudSink`: đổi envelope thành `POST /edge/v1/dispense-sessions` (chỉ LÍT, không gửi trường tiền) và `heartbeat`. Xe và tài xế gửi theo MÃ, server tự tra ra. |
| `auth` | (chưa làm) xác thực kiểu khác khóa API. |

## Dữ liệu giả mặc định (`MockConfig::default()`)

| Mục | Số lượng |
|---|---|
| Tài xế | 300 (mã người 1001 đến 1300, mã nhân viên `DRV0001`..) |
| Xe | 150 (mã người 1 đến 150, mã nhân viên `VEH0001`.., có biển số) |
| Trụ, cảm biến, máy chấm công | 3 mỗi loại (`COM1` đến `COM3`, serial 1234 đến 1236, `T1` đến `T3` ở `192.168.1.101` đến `103`) |
| Credential | 805: thẻ cho cả 450 người, mặt cho khoảng 80% tài xế (kèm 240 ảnh mặt dạng URL), vân tay cho khoảng 1/3 tài xế, và các thẻ cũ đã thu hồi |
| Tổng thay đổi | 1504, chia lô 200 |

Có đủ các tình huống thật để thử luật: người bị cấm, ngừng hoạt động, hết hạn, chưa tới hạn, thẻ đã thu hồi kèm thẻ cấp lại. Xe chỉ có thẻ NFC. Người luôn đứng trước credential của họ trong lô (adapter-sqlite đòi thứ tự này). Mọi `version` bằng 1.

`update_wave` là một đợt cập nhật mẫu (cấm một tài xế, thu hồi thẻ rồi cấp thẻ mới, thêm một tài xế) để thử kéo tăng dần: `source.publish(update_wave(&config))`, rồi kéo tiếp từ cursor cũ chỉ nhận phần mới.

**Đã kiểm chứng:** dữ liệu mặc định áp sạch vào `adapter-sqlite` thật (450 người, 805 credential, 240 ảnh mặt, 3465 dòng đồng bộ gồm 3 máy x 1155 bản ghi), kể cả đợt cập nhật (tài xế bị cấm sinh hành động `Delete`). Kiểm bằng một test tạm rồi gỡ ra, vì adapter không được phụ thuộc adapter khác; khi có `edge-service` thì đây là một test luồng chính thức ở đó.

## Test (31 test đạt, 5 chờ server thật)

Dữ liệu: số lượng 300/150/3, xác định, đổi hạt giống thì đổi tên nhưng không đổi mã, xe chỉ có thẻ, mã duy nhất (người, mã nhân viên, credential, số thẻ đang hiệu lực, COM, địa chỉ máy), vừa ràng buộc DB (mã chữ và số tối đa 32, version từ 1), người đứng trước credential, có đủ các ca đặc biệt, mỗi trụ đủ cảm biến và máy chấm công.

Nguồn: kéo hết các lô theo cursor đúng thứ tự, kéo từ cuối thì rỗng, cursor sai là `InvalidData`, kéo lại cùng cursor cho cùng kết quả, đợt cập nhật nhận được từ cursor cũ, cấu hình nhỏ cũng dùng được.

Catalog và nguồn tệp (13): chuyển đúng thứ tự thay đổi, từ chối mã trùng, xe có mặt, hiệu lực ngược, ảnh sai chỗ, hai credential đang dùng cùng số, `version` 0; nguồn tệp trả toàn bộ rồi rỗng khi cùng cursor, thấy thay đổi sau khi sửa tệp, tệp chưa có hay hỏng.

Cloud giả: loại trùng theo `id`, giả lập lỗi tạm thời và từ chối.

Còn `#[ignore = "chờ server thật"]`: `parses_changes_response_into_typed_changes`, `parses_topology_changes_pump_sensor_terminal`, `publish_sends_idempotency_key_header`, `classifies_5xx_and_timeouts_as_retryable`, `classifies_4xx_as_rejected_not_retryable`.

## Ghi chú

- Giao thức tới cloud chưa chốt (HTTP hay MQTT). Bản thật dự kiến: HTTP, gửi kèm `Idempotency-Key`; 5xx và hết giờ là lỗi thử lại được, 4xx là từ chối hẳn (cách phân loại đã được thể hiện trong `MockCloudSink`).
- Mật khẩu máy chấm công trong dữ liệu giả (`mock-password-N`) là giả; ở bản thật server gửi kèm theo thiết kế (mạng LAN).