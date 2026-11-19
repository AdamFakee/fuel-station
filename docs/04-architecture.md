# Kiến trúc hệ thống

## 1. Bức tranh chung

```text
 [Xe: thẻ NFC]   [Tài xế: vân tay / mặt / thẻ]
        \               /
         v             v
   [Thiết bị định danh (máy chấm công)]
              |  mạng LAN (sự kiện "ai vừa quẹt")
              v
  ┌───────────────────────────────────────────────────┐
  │ MINI SERVER (không màn hình) - service Rust       │
  │   nhận định danh → kiểm tra → ra lệnh cột bơm      │
  │   FSM từng cột • SQLite • hàng đợi đồng bộ • API   │
  └───────────────┬─────────────────────┬─────────────┘
                  | RS-485              | Internet (khi có)
                  v                     v
        [Bộ số / mạch cột bơm]     [Đám mây: báo cáo, xem từ xa]
                  |
              [Cột bơm]

  [Web / app React] ──(mạng LAN)──▶ API trên Mini Server (đăng ký khuôn mặt, quản lý)
```

Mini Server là **bộ não tại biên (edge)**: mọi quyết định "cho đổ hay không" nằm ở đây, chạy được khi
mất Internet. Đám mây chỉ nhận dữ liệu tổng hợp sau.

## 2. Một lượt đổ (trình tự)

```text
Thiết bị định danh   Mini Server (controller + FSM)        Bộ số cột bơm
       |  xe + tài xế            |                              |
       |------------------------>| kiểm tra hợp lệ, hạn mức      |
       |                         |--- RemoteControl ON --------->|
       |                         |--- SetLimit (ml) ------------>|
       |                         |--- AllowPump ---------------->|   FSM: Ready
       |                         |                              |
       |                         |    (tài xế bóp cò)           |
       |                         |--- ReadStatus (mỗi ~1s) ----->|   FSM: Pumping
       |                         |<-- Pumping, đã bơm X ml ------|
       |                         |--- ReadStatus --------------->|
       |                         |<-- Finished, Z ml, seq -------|
       |                         |--- lưu giao dịch (SQLite)     |
       |                         |--- AllowPump OFF (khoá) ----->|   FSM: Locked
       |                         |--- đẩy lên cloud khi có mạng  |
```

## 3. Các lớp trong code

```text
crates/
  montech-codec   LOGIC THUẦN   byte <-> lệnh/phản hồi có kiểu (không I/O)
  pump-fsm        LOGIC THUẦN   (trạng thái, sự kiện) -> (trạng thái mới, hành động)
  montech-sim     GIẢ LẬP       bộ số giả: nhận byte, trả byte (dùng để test, demo)
  edge-service    VỎ I/O        transport -> link -> controller, nối codec + fsm
```

Hướng phụ thuộc (mũi tên = "dùng"):

```text
edge-service ──▶ pump-fsm
     │
     ├────────▶ montech-codec ◀── montech-sim
     └────────▶ montech-sim   (chỉ để chạy demo/test; bản thật dùng transport serial)
```

Nguyên tắc: **lõi thuần ở dưới, I/O ở trên.** `montech-codec` và `pump-fsm` không biết gì về
serial, mạng, thời gian thực nên test bằng `cargo test` rất nhanh. `pump-fsm` không phụ thuộc
`montech-codec`; `edge-service` làm bước phiên dịch giữa hai bên (`map_state` trong `controller.rs`).

## 4. Mô hình chạy (Tokio)

- Một **controller task** cho mỗi cột bơm. Vòng lặp `select!` chờ hai nguồn:
  - lệnh ủy quyền từ nơi khác (`mpsc::Receiver<Authorization>`),
  - nhịp hỏi trạng thái (`interval`).
- Controller trả kết quả ra ngoài qua `mpsc::Sender<Output>` (`Record` giao dịch, `Alert` cảnh báo).
- Mỗi sự kiện đi qua `Machine::handle` → danh sách `Action`; hành động có thể sinh sự kiện mới
  (mở khoá xong → `EnableDone`), nên xử lý bằng hàng đợi (`drain`).
- Tương lai: task đồng bộ cloud, task API (axum), task nhận sự kiện định danh. Tách riêng để lỗi một
  phần không kéo sập vòng điều khiển cột bơm.

## 5. Mô hình lỗi: "khi nào cũng ưu tiên khoá"

| Sự cố | Hệ thống làm gì |
|---|---|
| Mở khoá không thành công | Ghi nhận thất bại, cảnh báo, gửi lệnh khoá |
| Mở khoá rồi không ai bơm quá thời gian chờ | Ghi `TimedOut`, khoá lại |
| Mất liên lạc bộ số (hỏi hụt liên tiếp) | `DeviceLost`: ghi lượng đã bơm (nếu có), cảnh báo, thử khoá |
| Thấy trụ đang bơm khi hệ thống ở `Locked` (bơm ngoài hệ thống, bộ số khởi động lại về thủ công) | Cảnh báo, giành lại quyền điều khiển rồi khoá |
| Khoá không được | `Faulted`, cảnh báo, chờ `Retry` |
| Khởi động service | Khoá cột bơm trước, rồi mới nhận việc |

Lệnh khoá luôn gửi `RemoteControl ON` trước `AllowPump OFF`, để khoá được cả khi bộ số vừa khởi động
lại và đang ở chế độ thủ công.

## 6. Giả định hiện tại và đối chiếu với thiết bị thật

| Giả định (đang nằm trong `montech-sim` / `pump-fsm`) | Bằng chứng từ thiết bị thật (18/11/2026) | Việc cần làm |
|---|---|---|
| Sau "kết thúc", trụ về "chờ" khi nhận lệnh khoá hoặc đặt lít mới | Chưa có dữ liệu | Giữ |
| **Chưa đặt lít thì chế độ điều khiển từ xa không cho bơm** | ⚠️ **Mâu thuẫn**: có lần bơm với lít cài đặt mặc định 50 000 000 ml, không có lệnh chuẩn bị ngay trước | Sửa `montech-sim` (mặc định 50 000 000 ml, vẫn cho bơm), thêm test đảm bảo FSM luôn khoá sau mỗi lần |
| Mất điện thì bộ số về chế độ thủ công | Chưa có dữ liệu | Giữ |
| Kết quả "kết thúc" còn đọc được cho đến khi có lệnh khoá | Phần mềm hãng lưu giao dịch khi thấy trạng thái kết thúc; không có dữ liệu về thời gian giữ | Giữ |

Hệ quả an toàn: trụ có thể **tiếp tục cho bơm** sau khi một lần bơm kết thúc (dữ liệu thật gợi ý trạng thái
"cho phép" được giữ, lít cài đặt về 50 000 000 ml). Vì vậy `Locking` sau **mọi** kết quả, khoá lúc khởi động
và phát hiện bơm ngoài hệ thống khi đang `Locked` (đã có trong `pump-fsm`) là các chốt chặn bắt buộc. Dữ liệu
hiện có không cho biết `0x02 OFF` có chặn lâu dài hay không, nên không được dựa vào điều đó.

Những điểm `edge-service` còn thiếu so với phần mềm test của hãng (khớp phản hồi theo serial/cmd/epoch, phát
hiện echo USB-RS485, kiểm tra trạng thái còn mới trước khi điều khiển, thứ tự `0x02` rồi `0x03`, giới hạn
lít, khoá duy nhất `(serial, số thứ tự)`) được liệt kê ở `docs/06-montech-test-tool.md`, mục 6.

Khi biết hành vi thật, sửa bộ giả lập trước rồi mới sửa FSM, và cập nhật test.

## 7. Việc chưa làm (có chủ đích)

Cổng serial thật, SQLite, đồng bộ cloud, API, nhận sự kiện định danh, nhiều cột bơm, cấu hình từ file,
log có cấu trúc, chạy như service. Thứ tự và cách làm: `docs/00-learning-path.md` (GĐ5-GĐ7).
