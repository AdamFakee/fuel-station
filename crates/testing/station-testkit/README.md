# station-testkit

Bản giả (fake) của mọi port, bộ test hợp đồng (contract) và dữ liệu mẫu thật.

**Tầng:** Test support  ·  **Thư mục:** `crates/testing/station-testkit`

## Input

- Kịch bản do bài test dựng: chuỗi credential, trạng thái bộ số, mốc thời gian.

## Output

- Bản giả cài các port, và hàm test hợp đồng cho từng port.

## Không làm

- Được dùng trong code chạy thật (chỉ dùng làm dev-dependency).
- Phụ thuộc adapter hay FSM.
- Dùng thư viện mock tự động: viết fake bằng tay.

## Phụ thuộc

- Crate trong workspace được phép: `station-core`, `station-ports`, `montech-codec`
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Cấu trúc `src/`

| Module | Việc |
|---|---|
| `clock` | `ManualClock`: tua thời gian bằng tay. |
| `identity` | `FakeIdentitySource`: bắn chuỗi credential định sẵn. |
| `directory` | `InMemoryDirectory`. |
| `pump` | `SimPump`: bộ số giả, nhận lệnh trả phản hồi theo kịch bản. |
| `announcer` | `RecordingAnnouncer`: ghi lại các thông báo đã được gọi. |
| `store` | `InMemoryStore`, `RecordingAuditLog`, `InMemoryOutbox`, `InMemoryRepo`. |
| `cloud` | `FakeCloudSink`, `FakeMasterData`. |
| `terminal` | `FakeTerminalAdmin`: ghi lại các lệnh nhận được. |
| `contract` | Hàm test hợp đồng cho từng port, chạy được với cả fake lẫn adapter thật. |

## File khác

- `fixtures/README.md`

## Test cần có

Đã có chỗ trong `src/tests.rs`, đánh dấu `#[ignore]`. Viết xong thì bỏ `ignore`.

- [ ] `manual_clock_advances_only_when_told`: ManualClock không tự chạy
- [ ] `fake_identity_source_replays_in_order`: đúng thứ tự đã nạp
- [ ] `recording_announcer_captures_calls`: ghi lại đủ

## Ghi chú

- Contract test: viết một lần, adapter thật và fake đều phải qua (adapter thật có thể cần `#[ignore = "hardware"]`).
