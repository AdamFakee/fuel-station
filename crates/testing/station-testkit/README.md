# station-testkit

Bản giả (fake) của các thiết bị, và (sau này) bộ test hợp đồng (contract) cho các port.

**Tầng:** Test support  ·  **Thư mục:** `crates/testing/station-testkit`

## Input

- Kịch bản do bài test dựng: chuỗi credential, trạng thái bộ số, mốc thời gian.

## Output

- Bản giả cài các port **thiết bị**: đồng hồ, luồng sự kiện máy chấm công, bộ số, loa, quản trị máy chấm công.

## Không làm

- Được dùng trong code chạy thật (chỉ dùng làm dev-dependency).
- Phụ thuộc adapter hay FSM.
- Dùng thư viện mock tự động: viết fake bằng tay.

## Phụ thuộc

- Crate trong workspace được phép: `station-core`, `station-ports`, `montech-codec`
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Cấu trúc `src/`

| Module | Việc | Trạng thái |
|---|---|---|
| `clock` | `ManualClock`: đồng hồ tua bằng tay; các bản sao dùng chung một mốc thời gian. | ✅ |
| `identity` | `FakeIdentitySource` và `IdentityHandle`: test nạp credential, mất kết nối; một handle tạo được nhiều nguồn cùng đọc một hàng đợi (khi hệ thống dựng lại luồng). | ✅ |
| `pump` | `SimPump` và `PumpHandle`: bộ số giả theo chu trình Montech (RemoteOn, AllowOn, SetLimit; bóp cò, bơm, tự dừng ở hạn mức; `AllowOff` cắt van; giữ `Finished` tới lần bơm mới), có công tắc lỗi: offline, từ chối `SetLimit`, từ chối `AllowOff`, bơm ngoài hệ thống. | ✅ |
| `announcer` | `RecordingAnnouncer`: ghi lại các thông báo đã gọi, có thể giả lập tắt. | ✅ |
| `terminal` | `FakeTerminalAdmin`: ghi lại các lệnh nhận được, giả lập máy tắt (`Unavailable`) hoặc từ chối (`Rejected`). | ✅ |
| `directory`, `store`, `cloud` | Bản giả trong bộ nhớ của các port dữ liệu. | ⏳ chưa làm (xem ghi chú) |
| `contract` | Hàm test hợp đồng cho từng port, chạy được với cả fake lẫn adapter thật. | ⏳ chưa làm |

## Test (6 test đạt)

`manual_clock_advances_only_when_told`, `fake_identity_source_replays_in_order`, `recording_announcer_captures_calls`, `sim_pump_follows_the_montech_cycle`,
`sim_pump_failure_switches_work`, `fake_terminal_admin_records_and_simulates_failures`.

## Ghi chú

- **Các port dữ liệu chưa có bản giả trong bộ nhớ.** Các test luồng của `edge-service` dùng **SQLite thật** (tệp tạm) cho `Directory`, `SalesStore`, `AuditLog`, `OutboxQueue`, `PartyRepo`
  và `MockMasterData`, `MockCloudSink` của `adapter-cloud-http`: thử trên adapter thật cho sát thực tế hơn, và đỡ phải giữ một bản giả thứ hai đồng bộ với SQLite. Bản giả trong
  bộ nhớ chỉ đáng viết khi có bộ test hợp đồng chạy chung cho cả hai (để chúng không lệch nhau).
- `SimPump` mô phỏng ở mức **lệnh của port** (`DriverCommand`), không ở mức khung RS-485. Test của `adapter-montech-serial` có bộ chuyển giả riêng ở mức byte (echo, rác, khung bị cắt).
- Contract test: viết một lần, adapter thật và fake đều phải qua (adapter thật có thể cần `#[ignore = "hardware"]`).