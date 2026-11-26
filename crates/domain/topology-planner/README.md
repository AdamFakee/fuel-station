# topology-planner

Hàm thuần: kiểm tra cấu hình trạm từ server (trụ, cảm biến, máy chấm công) và so khớp với các trụ đang chạy để biết cần bật, dừng hay nối lại gì.

**Tầng:** Lõi thuần (domain)  ·  **Thư mục:** `crates/domain/topology-planner`

## Input

- `PumpConfig`: cấu hình mong muốn (từ DB): trụ (`id`, `name`, `enabled`), cảm biến (`SensorConfig`: serial, cổng COM, baud) và máy chấm công
  (`TerminalConfig`: mã, IP, cổng, https, tài khoản, `Password`). Cảm biến và máy chấm công là `Option` để bắt được cấu hình thiếu.
- `RunningPump`: trạng thái đang chạy: cấu hình đang dùng và `PumpActivity` (`Idle`, `SessionPending`, `Pumping`).

## Output

- `validate(&[PumpConfig]) -> Result<(), Vec<ConfigError>>`: báo **toàn bộ** lỗi một lượt; có lỗi thì từ chối cả bản, không áp nửa vời.
- `plan(desired, running) -> Vec<TopologyAction>`: `StartPump`, `StopPump`, `RestartSensorLink`, `ReconnectTerminal`, `PushFullCatalog`.

## Không làm

- Mở cổng COM hay kết nối máy chấm công (việc của `edge-service`).
- Đọc DB hay đồng hồ.
- Dừng một trụ đang bơm: chỉ dừng khi đã khóa.

## Phụ thuộc

- Crate trong workspace được phép: `station-core`
- Thư viện ngoài: chỉ `thiserror`, `serde`. Thêm cái khác phải sửa `scripts/deps-rules.json` (cố ý, để phải cân nhắc).
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Luật kiểm tra (`validate`)

| Lỗi | Khi nào |
|---|---|
| `DuplicatePumpId` | hai trụ cùng mã |
| `MissingSensor`, `MissingTerminal` | trụ thiếu cảm biến hoặc máy chấm công |
| `EmptyComPort` | cổng COM rỗng (hoặc chỉ có khoảng trắng) |
| `DuplicateComPort` | hai trụ cùng cổng COM (cảm biến nhận diện theo cổng COM + serial; serial được phép trùng, mặc định 1234) (không phân biệt hoa thường: `com1` và `COM1` là một) |
| `SharedTerminal` | hai trụ dùng chung một mã máy chấm công |
| `DuplicateTerminalAddress` | hai máy cùng IP và cổng (cùng IP khác cổng thì hợp lệ) |
| `InvalidHost` | địa chỉ không phải IP |
| `InvalidPort` | cổng ngoài 1 đến 65535 |

## Luật áp dụng (`plan`)

| Cấu hình mong muốn | Đang chạy | Việc | Điều kiện an toàn |
|---|---|---|---|
| bật | chưa chạy | `StartPump`, kèm `PushFullCatalog` nếu máy chấm công chưa có trong hệ thống | không |
| tắt, hoặc bị gỡ khỏi cấu hình | đang chạy | `StopPump` | trụ đã khóa (`Idle` hoặc `SessionPending`); đang bơm thì chờ |
| bật | đổi COM, baud hoặc serial | `RestartSensorLink` | trụ đã khóa |
| bật | đổi IP, cổng, tài khoản, mật khẩu... | `ReconnectTerminal` (kèm `PushFullCatalog` nếu mã máy mới) | không có phiên đang chờ ghép cặp |
| khớp | khớp | không làm gì | |

Chưa an toàn thì **không sinh lệnh**; lần so khớp sau (khi trụ đã rảnh) sẽ sinh. Không cần hàng đợi "việc chờ" riêng.

## Test (23 test, đều đạt)

Kiểm tra: `accepts_three_pumps_each_with_one_sensor_and_one_terminal`, `rejects_pump_without_sensor_or_terminal`,
`rejects_duplicate_sensor_serial`, `rejects_two_pumps_sharing_one_terminal`, `rejects_invalid_host_port_or_empty_com_port`,
`rejects_port_above_65535`, `rejects_two_pumps_sharing_one_com_port`, `rejects_two_terminals_with_same_host_and_port`,
`accepts_same_host_with_different_ports`, `reports_every_error_not_just_the_first`, `rejects_duplicate_pump_id`.

Áp dụng: `starts_enabled_pump_that_is_not_running`, `does_nothing_for_disabled_pump_that_is_not_running`,
`stops_disabled_pump_only_after_it_is_locked`, `waits_while_pump_is_pumping_instead_of_stopping`,
`stops_pump_removed_from_config_only_when_locked`, `restarts_sensor_link_when_com_or_baud_changes_and_locked`,
`reconnects_terminal_when_host_or_password_changes`, `pushes_full_catalog_to_new_terminal`,
`switching_a_pump_to_a_new_terminal_reconnects_and_pushes_full_catalog`, `no_actions_when_running_state_matches`,
`does_not_start_a_pump_with_missing_sensor_or_terminal`.

Bí mật: `never_includes_terminal_password_in_debug_output`.

## Ghi chú

- Triển khai đầu tiên: 3 trụ. Cấu hình lấy từ server, **không sửa tại máy cục bộ**. Chi tiết: `docs/07-local-data.md` mục 2.4.
- **`Password`** là `Secret` của `station-core` (dùng chung với `station-ports`): `Debug` luôn in `Secret(***)`; chỉ `expose()` mới lấy được giá trị thật (dùng ở chỗ đăng nhập máy chấm công).
  Thông báo lỗi cũng không bao giờ chứa mật khẩu.
- **Hai mức "an toàn" khác nhau** (`PumpActivity`): đóng cổng COM hay dừng trụ cần trụ **không đang bơm**; nối lại máy chấm công cần **không có
  phiên đang chờ ghép cặp** (nối lại giữa chừng sẽ mất lượt quẹt đầu, còn trụ đang bơm thì không ảnh hưởng vì đã được cấp quyền).
- **Port là `u32`** (không phải `u16`) để cấu hình sai đọc từ DB (0, 70000) vẫn đưa vào được và bị báo `InvalidPort`, thay vì lỗi chuyển kiểu ở adapter.
- **Host chỉ nhận IPv4 `a.b.c.d`**, không nhận tên miền hay IPv6, khớp "máy chấm công có IP tĩnh" trong LAN. Tự đọc bằng `parse_ipv4` vì kiểm tra
  ranh giới cấm `std::net` ở tầng thuần (dù chỉ để đọc chuỗi). Cần IPv6 thì nới luật đó rồi dùng `IpAddr`.
- Trụ có `enabled = false` vẫn bị `validate` kiểm tra như trụ khác (cấu hình sai thì từ chối cả bản).
- `PushFullCatalog` chỉ báo hiệu cho `edge-service` kích hoạt đồng bộ; việc chọn người cần đẩy và chuỗi lệnh là của `sync-planner` (máy mới chưa có dấu vân tay nào nên nhận toàn bộ người).
