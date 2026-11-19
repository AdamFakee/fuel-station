# edge-service

Chương trình chạy trên mini server: nối adapter vào port, điều phối các FSM, chạy các task nền.

**Tầng:** Application  ·  **Thư mục:** `crates/app/edge-service`

## Input

- Cấu hình cục bộ TỐI THIỂU: địa chỉ server, mã trạm, token, thư mục dữ liệu. (Trụ, cảm biến, cổng COM, máy chấm công đều LẤY TỪ SERVER.)
- `Credential` từ `IdentitySource` (mỗi trụ một luồng, theo máy chấm công của trụ).
- `Reply`, `Status` từ `PumpDriver`.
- Tick từ `Clock`.
- Thay đổi danh mục từ `MasterDataSource`.

## Output

- Event đưa vào các FSM; thực thi Effect: gửi lệnh, phát thông báo, lưu giao dịch, ghi log, đẩy outbox.
- Log có cấu trúc.

## Không làm

- Chứa luật nghiệp vụ (luật nằm ở FSM và `access-policy`).
- Để một task hỏng làm sập vòng điều khiển cột bơm.

## Phụ thuộc

- Crate trong workspace được phép: `station-core`, `station-ports`, `montech-codec`, `pairing-fsm`, `pump-fsm`, `access-policy`, `sync-fsm`, `sync-planner`, `topology-planner`, `adapter-hikvision`, `adapter-montech-serial`, `adapter-sqlite`, `adapter-cloud-http`
- Dev-dependency: `station-testkit`
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Cấu trúc `src/`

| Module | Việc |
|---|---|
| `config` | Đọc cấu hình cục bộ tối thiểu (server, mã trạm, token, thư mục dữ liệu). KHÔNG chứa trụ hay cổng COM. |
| `topology_task` | Đọc cấu hình trạm từ DB, hỏi `topology-planner` cần bật, dừng, nối lại gì, rồi thực thi. Chỉ dừng trụ đã khóa. |
| `wiring` | Composition root: dựng adapter, nối vào port. Nơi DUY NHẤT biết mọi thứ. |
| `system_clock` | `SystemClock`: cài `Clock` bằng đồng hồ hệ thống. |
| `pump_task` | Một task cho mỗi cột bơm: hỏi trạng thái định kỳ, đưa Event vào `pump-fsm`, thực thi Effect. |
| `identity_task` | Nhận `Credential`, tra `Directory`, `access-policy`, đưa vào `pairing-fsm`. |
| `sync_task` | Chạy nhịp `sync-fsm`, `sync-planner`, `MasterDataSource`, `TerminalAdmin`. |
| `outbox_relay` | Đọc `OutboxQueue`, gửi `CloudSink`, đánh dấu kết quả. |

## Test tích hợp

Mỗi luồng trong `docs/architecture.html` một file trong `tests/`:

- [ ] `tests/flow_1_normal_fueling.rs`: Luồng 1: mặt + thẻ xe, mở khóa, bơm, ghi giao dịch, khóa lại
- [ ] `tests/flow_2_ready_timeout.rs`: Luồng 2: mở khóa nhưng không ai bơm (nhắc 20 s, khóa 60 s)
- [ ] `tests/flow_3_unlock_failed.rs`: Luồng 3: bộ số từ chối, hoàn nguyên, FAULTED nếu khóa cũng lỗi
- [ ] `tests/flow_4_external_pumping.rs`: Luồng 4: có người bơm khi cột đang khóa
- [ ] `tests/flow_5_auth_rejected.rs`: Luồng 5: xác thực bị từ chối (Unknown, Blocked, Expired)
- [ ] `tests/flow_6_catalog_sync.rs`: Luồng 6: đồng bộ từ cloud về máy chấm công
- [ ] `tests/flow_7_terminal_offline_retry.rs`: Luồng 7: máy chấm công offline, thử lại
- [ ] `tests/flow_8_revoke_card.rs`: Luồng 8: thu hồi thẻ có hiệu lực ngay
- [ ] `tests/flow_9_startup_from_server_config.rs`: Luồng 9: khởi động, lấy cấu hình trạm từ server rồi dựng 3 trụ (chưa có mạng thì chờ)
- [ ] `tests/flow_10_disable_pump_while_running.rs`: Luồng 10: server tắt một trụ khi đang chạy (chờ khóa mới dừng)

## Ghi chú

- Test tích hợp nằm ở `tests/`, mỗi luồng một file, khớp 10 luồng trong `docs/architecture.html`.
- **Khởi động:** đọc cấu hình cục bộ tối thiểu, đọc cấu hình trạm đã lưu (nếu có), hỏi server bản mới. Lần đầu mà chưa có mạng và chưa có gì đã lưu thì **chờ**, thử lại theo backoff, ghi log rõ (không chạy trụ nào).
- Cấu hình trạm **chỉ do server sửa**; máy cục bộ không có đường sửa.
- **Feature `debug`** (mặc định tắt): bật module `debug_bus` phát Event, Effect, khung RS-485, trạng thái FSM cho công cụ dev
  (`tools/dev-console`). Chỉ quan sát. Bản triển khai không bật feature này.
- Chỉ dùng bản giả từ `station-testkit`, không cần phần cứng.
