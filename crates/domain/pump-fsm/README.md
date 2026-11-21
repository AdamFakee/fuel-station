# pump-fsm

Máy trạng thái một cột bơm: khóa, mở, chờ bóp cò, bơm, khóa lại. Luôn ưu tiên khóa.

**Tầng:** Lõi thuần (domain) · **Thư mục:** `crates/domain/pump-fsm`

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

- [x] `normal_flow_locked_to_pumping_to_locked`: đường chuẩn: mở khóa, bóp cò, bơm xong, khóa lại
- [x] `unlock_sends_allow_then_set_limit_in_order`: 0x02 ON rồi 0x03 (RemoteOn không nằm trong chuỗi mở khóa)
- [x] `connecting_turns_remote_on_once_then_locks_before_accepting_work`: nối bộ số: 0x01 ON một lần, ACK thì 0x02 OFF (khóa), ACK thì `Locked`; chưa nhận việc khi đang nối
- [x] `a_rejected_remote_on_faults_and_retry_reconnects`: bộ số không nhận RemoteOn thì `Faulted`; `Retry` làm lại từ đầu
- [x] `reminds_once_after_idle_prompt_without_trigger`: 20 s chưa bóp cò thì nhắc một lần
- [x] `locks_and_records_timed_out_when_ready_timeout_elapses`: 60 s thì khóa và ghi timed_out
- [x] `reverts_with_allow_off_when_set_limit_rejected`: 0x03 bị từ chối thì hoàn nguyên 0x02 OFF
- [x] `locks_after_every_result_including_failures`: khóa sau mọi kết quả
- [x] `takes_back_control_and_alerts_when_pumping_while_locked`: bơm ngoài hệ thống: giành lại quyền, khóa, cảnh báo
- [x] `enters_faulted_when_lock_fails_and_waits_for_retry`: khóa không được thì FAULTED, chờ Retry
- [x] `locks_on_startup_before_accepting_work`: khởi động: khóa trước

## Ghi chú

- Mốc 20 s và 60 s là cấu hình, không phải hằng số ẩn.
