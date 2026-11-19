# pump-fsm

Máy trạng thái một cột bơm: khóa, mở, chờ bóp cò, bơm, khóa lại. Luôn ưu tiên khóa.

**Tầng:** Lõi thuần (domain)  ·  **Thư mục:** `crates/domain/pump-fsm`

## Input

- `Event::Authorized`.
- `Event::Reply` (ACK, trạng thái bộ số đã giải mã).
- `Event::CommandRejected`.
- `Event::Tick` (mốc thời gian).
- `Event::Cancel`, `Event::Retry`.

## Output

- Trạng thái: `LOCKED`, `ENABLING`, `READY`, `PUMPING`, `LOCKING`, `FAULTED`.
- `Vec<Effect>`: `Send(lệnh)`, `Announce(Ready | Idle | Timeout | Error)`, `Record(giao dịch)`, `Alert`.

## Không làm

- Gọi serial, đọc đồng hồ, sleep.
- Lưu trạng thái xuống DB (khởi động lại luôn khóa, nên không cần).
- Biết người dùng là ai (việc của luồng xác thực).

## Phụ thuộc

- Crate trong workspace được phép: `station-core`
- Thư viện ngoài: chỉ `thiserror`, `serde`. Thêm cái khác phải sửa `scripts/deps-rules.json` (cố ý, để phải cân nhắc).
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Test cần có

Đã có chỗ trong `src/tests.rs`, đánh dấu `#[ignore]`. Viết xong thì bỏ `ignore`.

- [ ] `normal_flow_locked_to_pumping_to_locked`: đường chuẩn: mở khóa, bóp cò, bơm xong, khóa lại
- [ ] `unlock_sends_remote_on_then_allow_then_set_limit_in_order`: 0x01 ON, 0x02 ON, 0x03: đúng thứ tự
- [ ] `reminds_once_after_idle_prompt_without_trigger`: 20 s chưa bóp cò thì nhắc một lần
- [ ] `locks_and_records_timed_out_when_ready_timeout_elapses`: 60 s thì khóa và ghi timed_out
- [ ] `reverts_with_allow_off_when_set_limit_rejected`: 0x03 bị từ chối thì hoàn nguyên 0x02 OFF
- [ ] `locks_after_every_result_including_failures`: khóa sau mọi kết quả
- [ ] `takes_back_control_and_alerts_when_pumping_while_locked`: bơm ngoài hệ thống: giành lại quyền, khóa, cảnh báo
- [ ] `enters_faulted_when_lock_fails_and_waits_for_retry`: khóa không được thì FAULTED, chờ Retry
- [ ] `locks_on_startup_before_accepting_work`: khởi động: khóa trước

## Ghi chú

- Mốc 20 s và 60 s là cấu hình, không phải hằng số ẩn.
