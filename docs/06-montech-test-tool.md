# Phần mềm test của hãng (Montech_UART2RS485) và bài học cho `edge-service`

Gói `MONTECH_UART2RS485_TEST.zip` do hãng gửi gồm file chạy `Montech_UART2RS485.exe`, hướng dẫn test
(`Hướng dẫn test bộ số có Uart2Rs485 v1.6.pdf`, `HUONG_DAN_NHANH.txt`), cấu hình `settings.json`, cơ sở dữ liệu
`data/montech.sqlite3` và giao diện web `static/`. Tài liệu này ghi lại **phần mềm đó làm gì** để ta bắt
chước phần đúng và tránh phần rủi ro.

## 1. Cách phân tích và giới hạn

- Phân tích **tĩnh**: đọc file, không chạy exe, không mở cổng COM, không ghi vào dữ liệu gốc (sao chép
  `montech.sqlite3` ra nơi khác rồi mở ở chế độ chỉ đọc).
- File exe là **Python 3.11 biên dịch bằng Nuitka** (ra mã máy), nên **không khôi phục được mã nguồn Python
  gốc**. Thứ đọc được là:
  - phần giao diện web ở dạng văn bản thường (`static/app.js`, `index.html`);
  - `settings.json` và `montech.sqlite3`;
  - các **hằng chuỗi** nằm trong exe (tên hàm, thông báo lỗi, đường dẫn API, câu SQL).
  Mọi kết luận về logic bên trong là **suy ra từ các hằng chuỗi đó**, không phải đọc mã.
- Hướng dẫn bàn phím của bộ số (bật điều khiển từ xa, chỉnh giá, xoá số liệu) nằm trong PDF hướng dẫn test;
  không chép lại các mã bàn phím ở đây. Xem thẳng PDF.

## 2. Cấu trúc của phần mềm

Ứng dụng web cục bộ: máy chủ HTTP của thư viện chuẩn Python + SQLite + `pyserial`, chỉ nghe `127.0.0.1:25130`.

| Module (suy ra từ tên trong exe) | Việc làm |
|---|---|
| `app.py` | Máy chủ HTTP đa luồng, giao diện web, kiểm tra Host/Origin, mã CSRF, tiêu đề bảo mật |
| `driver.py` | `Controller`: **một luồng duy nhất** sở hữu cổng RS-485 (`RS485-single-master`), hàng đợi lệnh, vòng hỏi định kỳ |
| `protocol.py` | Khung 0x7E ... 0x7F, `FrameReader`, XOR CRC, `decode_ack`, `decode_reading`, u32 little-endian |
| `storage.py` | Lưu giao dịch và nhật ký thao tác vào SQLite |
| `settings.py` | Đọc và ghi `settings.json` |

Giao diện web gọi các API cục bộ sau.

| Đường dẫn | Việc làm |
|---|---|
| `GET /api/me` | Trả mã CSRF cho phiên |
| `GET /api/status` | Trạng thái từng trụ, tổng hợp, nhật ký RX/TX gần nhất |
| `GET /api/ports` | Liệt kê cổng COM |
| `GET, POST /api/config` | Đọc và lưu cấu hình |
| `GET /api/sales?limit=` | Lịch sử giao dịch |
| `GET /api/actions` | Nhật ký thao tác điều khiển |
| `GET /api/export.csv` | Xuất CSV giao dịch |
| `POST /api/command` | Gửi lệnh (`remote_on`, `remote_off`, `pump_allow`, `pump_stop`, `set_liters`, `print_bill`, `prepare_pump`) |
| `POST /api/history/clear` | Xoá lịch sử test (cần xác nhận riêng) |

Cấu hình mặc định (`settings.json`):

```json
{ "port": "COM7", "baud": 9600, "bytesize": 8, "parity": "N", "stopbits": 1.0,
  "pumps": [{ "serial": 1234, "name": "Trụ 1" }],
  "poll_cmd": 6, "poll_seconds": 1.0, "timeout_seconds": 0.9, "writes_enabled": true,
  "listen_host": "127.0.0.1", "listen_port": 25130 }
```

Cơ sở dữ liệu SQLite:

```sql
sales(id, received_at, serial, pump_name, sale_no, configured_ml, pumped_ml, cost_raw, unit_price_raw,
      total_volume_raw, total_cash_raw, source_cmd, raw_hex, UNIQUE(serial, sale_no))
actions(id, created_at, username, serial, action, value, outcome, detail)
history_clear_markers(serial, sale_no)
```

Điểm hay: mỗi giao dịch giữ nguyên **khung hex gốc** (`raw_hex`) để đối soát, và khoá duy nhất
`(serial, sale_no)` giúp lưu lại nhiều lần vẫn không trùng.

## 3. Quy tắc an toàn trong `driver.py` (suy ra từ thông báo trong exe)

1. **Không bao giờ tự gửi lệnh ghi.** Chỉ hỏi trạng thái tự động; mọi lệnh điều khiển do người dùng bấm.
2. **Một chủ duy nhất trên bus.** Chỉ một luồng đọc ghi cổng RS-485, lệnh vào hàng đợi.
3. **Chỉ nhận phản hồi đúng**: bỏ phản hồi khác serial, khác lệnh hoặc khác epoch (epoch phản hồi là bản
   chép lại của yêu cầu).
4. **Phát hiện echo USB-RS485**: nếu bộ chuyển tự echo, khoá điều khiển để tránh "phản hồi thành công giả"
   (xem `docs/02-montech-protocol.md`, mục 6.8).
5. **Từ chối điều khiển nếu không có trạng thái mới trong 5 giây** ("Chưa có trạng thái trụ bơm mới trong 5 giây").
6. **Điều kiện theo trạng thái trụ**:
   - `remote_on` bị từ chối khi trụ **đang bơm** (0x02) hoặc trạng thái không xác định;
   - `remote_off`, `pump_allow`, `set_liters`, `prepare_pump` chỉ khi trụ **chờ** (0x01) hoặc **kết thúc** (0x03);
   - `print_bill` chỉ khi **kết thúc**.
7. **`prepare_pump` = `0x02 ON` rồi `0x03` (đặt lít)**, và chỉ sau khi đã có ACK của `0x01 ON` trong phiên.
   Nếu `0x03` hỏng sau khi `0x02 ON` đã thành công thì **hoàn nguyên** bằng `0x02 OFF`; nếu không xác nhận
   được việc đóng van thì báo "dùng dừng an toàn tại trụ".
8. **Lệnh DỪNG có ưu tiên cao nhất**: ngắt vòng hỏi, huỷ các lệnh đang chờ, và chặn việc bắt đầu chuẩn bị bơm.
9. **Giới hạn lít 0,100 đến 500,000 lít**, làm tròn đến mililít.
10. **Lưu giao dịch khi thấy trạng thái "kết thúc"**, mỗi lần bơm một dòng.
11. Điều kiện nút trên giao diện: chỉ cho chuẩn bị bơm khi trụ online, ở trạng thái chờ hoặc kết thúc và `0x01 ON` đã được xác nhận.

## 4. Dữ liệu thật thu được

Xem `docs/02-montech-protocol.md`, mục 7: 17 khung `0x06` thật, thứ tự trường và đơn vị đã xác nhận, các
quan sát về lít mặc định 50 000 000 ml và việc trụ vẫn cho bơm sau khi kết thúc.

## 5. Quy trình test của hãng (để làm bàn thử)

Bộ số thử có **công tắc hành trình** (dập vào là START, thả ra là STOP) và **encoder** giả lập bơm. Cắm
USB-RS485 vào cổng A/B, nhập đúng serial (mặc định xuất xưởng `1234`), bật điều khiển từ PC, chuẩn bị bơm với
số lít, rồi dập công tắc. Đây là cách dựng bàn thử để chạy `edge-service` với thiết bị thật.

## 6. So sánh với `edge-service` hiện tại và việc cần làm

| # | Phần mềm hãng | `edge-service` hiện tại | Việc cần làm |
|---|---|---|---|
| 1 | Chỉ nhận phản hồi khớp serial, lệnh, epoch | `PumpLink::call_ack` chỉ kiểm `status == 0` | Kiểm `header.serial`, `header.epoch` và `cmd` khớp yêu cầu |
| 2 | Phát hiện echo USB-RS485 | Chưa có; `0x02 ON` thành công giống hệt khung gửi nên echo sẽ bị coi là thành công | Phát hiện echo ở lệnh đọc, khoá điều khiển khi thấy echo |
| 3 | Từ chối điều khiển nếu không có trạng thái mới trong 5 giây | `Authorization` được xử lý ngay, không kiểm tra lần hỏi gần nhất | Ghi nhớ thời điểm hỏi thành công gần nhất, từ chối uỷ quyền khi quá hạn (kèm `Alert`) |
| 4 | Lệnh DỪNG ưu tiên, huỷ lệnh chờ | `Event::Cancel` có trong FSM nhưng controller chỉ nhận `Authorization` | Thêm kênh huỷ vào `Controller::run` |
| 5 | `0x02 ON` rồi `0x03` | `PumpLink::enable` gửi `0x01`, `0x03`, rồi `0x02` | Đổi thứ tự cho khớp phần mềm hãng (`0x02` rồi `0x03`), vì thứ tự này đã chạy đúng trên thiết bị thật |
| 6 | Không gửi `0x01 ON` khi đang bơm | `PumpLink::lock` luôn gửi `0x01 ON` trước `0x02 OFF`, kể cả khi đang bơm | Khoá bằng `0x02 OFF` trước, chỉ gửi `0x01 ON` khi trụ không đang bơm (đúng như phần mềm hãng) |
| 7 | Giới hạn lít 0,1 đến 500 L | `limit_ml` là `u32` bất kỳ | Kiểm khoảng hợp lệ trước khi cho `Authorized` |
| 8 | Khoá duy nhất `(serial, sale_no)`, lưu `raw_hex` | `Outcome::Completed { seq }` có số thứ tự nhưng chưa có kho lưu | Khi làm SQLite, dùng `(serial, seq)` làm khoá duy nhất; lưu khung hex gốc |
| 9 | Hỏi bằng `0x06` (có tổng lít, tổng tiền) mỗi 1 giây, timeout 0,9 giây | `read_status` dùng `0x04`; `deploy/config.example.toml` ghi `poll_interval_ms = 200` | Cân nhắc dùng `0x06` để đối soát tổng lít với tổng các giao dịch ghi được; chọn chu kỳ hỏi phù hợp timeout |
| 10 | Mặc định 9600 8N1 | `deploy/config.example.toml`: `baud_rate = 9600` | Khớp, không cần làm gì |
| 11 | Lít mặc định của bộ số 50 000 000 ml | `montech-sim` giả định "chưa đặt lít thì không cho bơm" | Sửa bộ giả lập cho khớp và thêm test luôn khoá sau mỗi lần |
| 12 | Bộ số **giữ kết quả "Kết thúc + số lít" của lần bơm trước** cho tới khi có lần bơm mới (thấy trên thiết bị thật) | `pump-fsm`: `Ready` + `Device(Finished, dispensed > 0)` thành `Completed`, nên vừa mở khóa đã ghi kết quả cũ và khoá lại | `Authorized` phải mang mốc (số thứ tự lần bơm hoặc tổng lít tích luỹ lúc mở khóa); chỉ tính "xong" khi số này đã tăng. Đã sửa ở `tools/console/pump.py` (`_is_new_sale`) kèm test, chưa sửa ở Rust |

Mục 3, 5, 6, 11, 12 liên quan **an toàn** nên cần làm trước khi nối cột bơm thật.
