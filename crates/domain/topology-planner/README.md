# topology-planner

Hàm thuần: kiểm tra cấu hình trạm từ server (trụ, cảm biến, máy chấm công) và so khớp với các trụ đang chạy để biết cần bật, dừng hay nối lại gì.

**Tầng:** Lõi thuần (domain)  ·  **Thư mục:** `crates/domain/topology-planner`

## Input

- Cấu hình trạm mong muốn (từ DB): danh sách trụ, mỗi trụ có một cảm biến (serial, cổng COM, baud) và một máy chấm công (IP, cổng, tài khoản).
- Trạng thái đang chạy: trụ nào đang có task, trụ đó đã KHÓA hay đang bơm/có phiên đang chờ.

## Output

- `validate`: `Ok` hoặc danh sách lỗi (từ chối cả bản, không áp nửa vời).
- `plan`: `Vec<TopologyAction>`: `StartPump`, `StopPump`, `RestartSensorLink`, `ReconnectTerminal`, `PushFullCatalog(terminal)`.

## Không làm

- Mở cổng COM hay kết nối máy chấm công (việc của `edge-service`).
- Đọc DB hay đồng hồ.
- Dừng một trụ đang bơm: chỉ dừng khi đã khóa.

## Phụ thuộc

- Crate trong workspace được phép: `station-core`
- Thư viện ngoài: chỉ `thiserror`, `serde`. Thêm cái khác phải sửa `scripts/deps-rules.json` (cố ý, để phải cân nhắc).
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Test cần có

Đã có chỗ trong `src/tests.rs`, đánh dấu `#[ignore]`. Viết xong thì bỏ `ignore`.

- [ ] `accepts_three_pumps_each_with_one_sensor_and_one_terminal`: cấu hình mẫu 3 trụ hợp lệ
- [ ] `rejects_pump_without_sensor_or_terminal`: thiếu cảm biến hoặc máy chấm công
- [ ] `rejects_duplicate_sensor_serial`: trùng serial cảm biến
- [ ] `rejects_two_pumps_sharing_one_terminal`: hai trụ dùng chung một máy chấm công
- [ ] `rejects_invalid_host_port_or_empty_com_port`: IP, cổng sai định dạng; com_port rỗng
- [ ] `rejects_two_pumps_sharing_one_com_port`: mỗi trụ một cổng COM riêng: hai trụ cùng COM thì từ chối
- [ ] `rejects_two_terminals_with_same_host_and_port`: hai máy chấm công cùng địa chỉ thì từ chối
- [ ] `starts_enabled_pump_that_is_not_running`: trụ bật mà chưa chạy thì StartPump
- [ ] `stops_disabled_pump_only_after_it_is_locked`: tắt trụ: chỉ dừng khi đã khóa
- [ ] `waits_while_pump_is_pumping_instead_of_stopping`: đang bơm thì KHÔNG dừng, chờ
- [ ] `restarts_sensor_link_when_com_or_baud_changes_and_locked`: đổi COM hoặc baud: mở lại, chỉ khi đã khóa
- [ ] `reconnects_terminal_when_host_or_password_changes`: đổi IP hoặc mật khẩu: nối lại máy chấm công đó
- [ ] `pushes_full_catalog_to_new_terminal`: máy chấm công mới: đẩy toàn bộ danh mục
- [ ] `no_actions_when_running_state_matches`: khớp rồi thì không làm gì
- [ ] `never_includes_terminal_password_in_debug_output`: Debug của cấu hình không in mật khẩu

## Ghi chú

- Triển khai đầu tiên: 3 trụ. Cấu hình lấy từ server, **không sửa tại máy cục bộ**.
- Quy tắc an toàn: thay đổi chỉ có hiệu lực khi trụ đã khóa. Chi tiết: `docs/07-local-data.md` mục 2.4.
