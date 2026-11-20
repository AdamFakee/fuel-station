# adapter-montech-serial

Gửi và nhận khung RS-485 với bộ số Montech qua cổng serial. Cài port `PumpDriver`.

**Tầng:** Adapter  ·  **Thư mục:** `crates/adapters/adapter-montech-serial`

## Input

- `DriverCommand` từ port `PumpDriver`: `RemoteOn`, `RemoteOff`, `AllowOn`, `AllowOff`, `SetLimit`, `ReadStatus`.
- Cấu hình cảm biến (từ server): cổng COM (riêng cho mỗi trụ, cố định), baud, serial (dùng để đóng khung lệnh).
- `Clock` (epoch gửi kèm mỗi lệnh là giây Unix lấy từ đồng hồ này).

## Output

- `DriverReply`: `Ack(lệnh)` hoặc `Status { state, dispensed, sale_seq }`.
- Lỗi có kiểu qua `PortError`: `Timeout` (không có phản hồi khớp), `Rejected` (status khác 0), `Unavailable` (cổng lỗi, hoặc không phân biệt được echo), `InvalidData` (lượng cài đặt vượt `u32`).

## Không làm

- Biết "khi nào nên mở khóa" (chỉ làm theo lệnh).
- Gọi adapter khác.
- Tự quyết thử lại (việc của lõi): mỗi `send` chỉ gửi đúng một lần.

## Phụ thuộc

- Crate trong workspace được phép: `station-core`, `station-ports`, `montech-codec`
- Thư viện ngoài: `serialport` (mở cổng COM).
- Dev-dependency: `station-testkit`
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Cấu trúc `src/`

| Module | Việc |
|---|---|
| `transport` | Trait `Transport` (gửi byte, đọc byte có thời gian chờ, bỏ byte cũ) và `SerialTransport` (cổng thật, 9600 8N1). Trait này **nội bộ của adapter**, để `driver` test được không cần cổng COM. |
| `echo` | `FrameScanner` (gom byte thành khung, chịu được rác và khung bị cắt) và luật về echo USB-RS485. |
| `driver` | `MontechPumpDriver<T: Transport>` cài `PumpDriver`: mã hóa bằng `montech-codec`, chỉ nhận phản hồi khớp serial, epoch và loại lệnh. |

## Cách xử lý echo

Bộ chuyển USB-RS485 có echo nghe lại chính khung ta gửi. Phản hồi thành công của `0x01 Off`, `0x02 Allow` và `0x05` lại **giống hệt** khung gửi đi, nên echo bị nhầm thành "bộ số đã xác nhận".

- Trước lệnh điều khiển đầu tiên, driver **dò echo** bằng một lệnh đọc (`0x06`): nhận về đúng khung mình gửi (9 byte Data, không hợp lệ làm phản hồi 37 byte) thì chắc chắn có echo.
- Có echo: khung giống hệt khung gửi bị bỏ. Lệnh mà phản hồi thật cũng giống hệt khung gửi (`RemoteOff`, `AllowOn`, in hóa đơn) **bị từ chối** (`Unavailable`), vì không phân biệt được ("khóa điều khiển" như phần mềm của hãng). Các lệnh còn lại (`RemoteOn`, `AllowOff`, `SetLimit`, đọc) vẫn chạy bình thường vì phản hồi thật khác khung gửi.
- Không có echo: phản hồi giống hệt khung gửi là ACK thật.

Hệ quả cần biết: nếu gặp bộ chuyển có echo thì không mở van (`AllowOn`) được. Giải pháp là đổi bộ chuyển không echo, không phải làm cho adapter đoán.

## Test (16 test đạt, 1 cần thiết bị thật)

Echo: `strips_echo_of_own_request_before_decoding`, `commands_whose_real_ack_equals_the_request_are_refused_when_echo_is_present`, `identical_ack_is_accepted_when_there_is_no_echo`, `echo_is_probed_once_before_the_first_control_command`.

Phản hồi lạc và hỏng: `ignores_replies_with_other_serial_command_or_epoch`, `a_corrupted_frame_is_skipped_and_the_next_valid_one_is_used`, `a_reply_split_across_several_reads_is_reassembled`.

Lỗi: `returns_timeout_error_when_no_valid_reply`, `only_stray_replies_then_silence_is_a_timeout`, `maps_nonzero_ack_status_to_rejected`, `a_limit_too_large_for_the_device_is_invalid_data_and_sends_nothing`.

Ánh xạ: `read_status_uses_the_extended_command_and_maps_all_fields`, `control_commands_send_the_right_command_codes_and_values`, `epoch_is_unix_seconds_taken_from_the_clock`.

Tách khung: `scanner_skips_garbage_splits_back_to_back_frames_and_resyncs`, `scanner_waits_for_the_rest_of_a_partial_frame`.

Cần thiết bị thật (`#[ignore = "hardware"]`): `hardware_read_status_returns_online_pump`.

## Ghi chú

- Test dùng `FakeTransport` ngay trong `tests.rs` (nhận khung ta gửi, trả các lần đọc do test dựng, kể cả echo và rác). Đọc rỗng nghĩa là hết thời gian chờ.
- **`SerialTransport` chưa chạy trên cổng COM thật** (không có thiết bị trong lúc viết): chỉ biên dịch và qua clippy. Phần logic quan trọng (khung, echo, khớp phản hồi) đều ở `driver` và `echo` nên đã test được.
- Thời gian chờ phản hồi mặc định 0,9 giây (như phần mềm hãng), đổi bằng `with_reply_timeout`. Không có vòng thử lại hay đếm thời gian tổng: một lần đọc rỗng là hết giờ.
- Đọc trạng thái dùng lệnh mở rộng `0x06` (có lượng đã bơm và số thứ tự lần bơm), không dùng `0x04`.