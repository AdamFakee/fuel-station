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
       |------------------------>| kiểm tra hợp lệ (Directory)   |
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

> **Đã thay bằng cấu trúc mới** (Ports and Adapters, 5 tầng): xem [`crates/README.md`](../crates/README.md) và
> [`05-project-structure.md`](05-project-structure.md). Bản cũ (`montech-sim`, `controller.rs`...) đã xóa khỏi thư mục làm
> việc, vẫn còn trong git (commit `f1ec61d`). Các mục 4 đến 6 bên dưới viết cho bản cũ, giữ lại làm tham khảo về mô hình chạy
> và về hành vi thật của bộ số (mục 6 vẫn đúng).

```text
crates/
  domain/    station-core, montech-codec, pairing-fsm, pump-fsm, access-policy, sync-fsm, sync-planner   (thuần)
  ports/     station-ports                                                                               (trait)
  adapters/  adapter-hikvision, adapter-montech-serial, adapter-sqlite, adapter-cloud-http               (thiết bị thật)
  testing/   station-testkit                                                                             (bản giả)
  app/       edge-service                                                                                (nối mọi thứ)
```

Nguyên tắc: **lõi thuần ở giữa, I/O ở rìa.** Phụ thuộc chỉ trỏ vào trong: adapter → port ← lõi. Luật được ép bằng
`scripts/check-deps.ps1`.

## 4. Mô hình chạy (Tokio, theo bản cũ)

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
lít, khoá duy nhất `(trụ, số thứ tự)`) được liệt kê ở `docs/06-montech-test-tool.md`, mục 6.

Khi biết hành vi thật, sửa bộ giả lập trước rồi mới sửa FSM, và cập nhật test.

## 7. Tên gọi của kiến trúc và thuật ngữ (để tìm đọc)

Kiến trúc này là **Hexagonal Architecture**, còn gọi **Ports and Adapters** (Alistair Cockburn): lõi nghiệp vụ
ở giữa, nói chuyện với bên ngoài qua **port** (`trait`), mỗi thiết bị hoặc dịch vụ thật là một **adapter** cài
port đó. Phần lõi theo kiểu **Functional Core, Imperative Shell**: FSM và luật là hàm thuần, chỉ `edge-service`
làm I/O.

| Mẫu | Thể hiện trong dự án |
|---|---|
| Hexagonal / Ports and Adapters | port là trait (`IdentitySource`, `PumpDriver`, `Directory`...), adapter cài port |
| Clean Architecture / Onion | phụ thuộc chỉ trỏ vào trong, lõi không biết I/O |
| Dependency Inversion (chữ D trong SOLID) | lõi và adapter cùng phụ thuộc vào trait, không phụ thuộc nhau |
| Functional Core, Imperative Shell | FSM và `access-policy` thuần; `edge-service` làm I/O |
| Composition Root | `edge-service` là nơi duy nhất nối adapter vào port |
| Event / Effect | lõi nhận `Event`, trả `Effect`, main thực thi |
| State Machine | mỗi quy trình là một FSM thuần |

Không phải: microservices, kiến trúc nhiều tầng kiểu MVC, DDD đầy đủ.

**Port** là một abstraction (trait): nói "cần làm được gì", không nói "làm thế nào". Đáng dùng khi có từ hai cách
cài đặt trở lên (thật và giả để test) hoặc thiết bị có thể đổi.

**Nhận diện và hợp lệ là hai việc riêng.** Máy chấm công chỉ báo *cách xác thực và mã số* (`Credential`), không
báo vai trò. `Directory` (port, đọc dữ liệu cục bộ) trả `Person { kind: Driver | Vehicle, ... }`, đó là nơi
duy nhất quyết định tài xế hay xe. `access-policy` (hàm thuần) nhận `Person` rồi trả `Accept` hoặc
`Reject(lý do)` (`Unknown`, `WrongKind`, `Blocked`, `Expired`, `NotYetValid`, `DirectoryError`). Lượng xăng không
giới hạn nên không có luật hạn mức. Không đọc được dữ liệu thì từ chối. Thiết kế dữ liệu, outbox và auth log: `docs/07-local-data.md`.

Trình tự: `Credential` → `Directory.resolve` → `access-policy.check` → `pairing-fsm` → `Authorize`.

**Đồng bộ xuống máy chấm công: một người một thao tác.** Máy chấm công khóa thẻ theo số thẻ và mặt theo mã nhân viên, nên đẩy từng bản
ghi theo chênh lệch phiên bản làm các lệnh "thêm" và "xóa" va nhau trên cùng một khóa (thu hồi thẻ rồi cấp lại đúng số thẻ, đổi ảnh mặt, cấm rồi bỏ cấm). Vì vậy
đơn vị đồng bộ xuống một máy là **một người** (`terminal_sync` chỉ có dòng `kind = 'party'`; thẻ và mặt đi cùng người). `sync-planner` (hàm thuần) băm trạng thái mong muốn của
người (từ DB cục bộ: hồ sơ, tập số thẻ đang hoạt động, mặt đang hoạt động) thành **dấu vân tay**; `edge-service` so với dấu vân tay đã đẩy thành công (`terminal_sync.pushed_fingerprint`):
giống thì bỏ qua, khác thì đặt lại cả người theo chuỗi cố định (người hoạt động: `UpsertPerson`, `DeleteAllCards`, `UpsertCard` từng thẻ, `UpsertFace` hoặc `DeleteFace`; người bị cấm hoặc ngưng: `DeletePerson`).
Chuỗi này không có lệnh xóa nào chạy sau lệnh thêm của cùng khóa. Thêm một kiểu nhận diện mới (ví dụ vân tay) chỉ cần đưa nó vào phần băm và thêm một bước vào chuỗi:
xem `crates/domain/sync-planner/README.md` và `docs/07-local-data.md` mục 2.3.

Từ khóa tìm đọc: "Hexagonal Architecture Cockburn", "Ports and Adapters", "Functional Core, Imperative Shell"
(Gary Bernhardt), "Dependency Inversion Principle", "Clean Architecture Robert C. Martin".

Bản có hoạt ảnh các luồng và mô tả từng module: `docs/architecture.html`.

## 8. Việc chưa làm (có chủ đích)

Cổng serial thật, SQLite, đồng bộ cloud, API, nhận sự kiện định danh, nhiều cột bơm, cấu hình từ file,
log có cấu trúc, chạy như service. Thứ tự và cách làm: `docs/00-learning-path.md` (GĐ5-GĐ7).
