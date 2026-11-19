# Giao thức bộ số Montech qua RS-485 (tóm tắt từ tài liệu v1.6)

Nguồn: `MT_UART2RS485_Frame format_v1.6.pdf` do nhà cung cấp gửi. Đây là **bản tóm tắt để lập trình**;
khi có mâu thuẫn thì tài liệu gốc và thiết bị thật là chuẩn. Code tương ứng: `crates/montech-codec`.

Đã đối chiếu thêm với **17 khung thật** do phần mềm test của hãng lưu lại (mục 7) và với hành vi của chính
phần mềm đó (`docs/06-montech-test-tool.md`). Chỗ nào đã xác nhận bằng thiết bị thật được đánh dấu ✅.

## 1. Vai trò

- RS-485 **half-duplex**: máy tính (master) hỏi, bộ số (slave) trả lời. Bộ số không tự gửi.
- Mỗi lệnh mang **số serial 4 byte** của bộ số, nên nhiều bộ số có thể chung một bus. Serial mặc định xuất
  xưởng là `1234` (theo hướng dẫn test của hãng).

## 2. Khung

```text
0x7E | Length | Cmd | Data (n byte) | CRC | 0x7F
```

- `Length` = số byte từ `Cmd` đến `CRC` = `1 + n + 1` (luôn >= 2).
- `CRC` = XOR các byte từ `Length` đến byte cuối của `Data`. ✅ (17/17 khung thật khớp)
- Số nhiều byte (u32) là **little-endian**. Ví dụ serial 1234 → `D2 04 00 00`.
- Ví dụ: `7E 03 99 31 AB 7F` (Cmd `0x99`, Data `0x31`, CRC = 03 ^ 99 ^ 31 = AB).

## 3. Lệnh

Mọi lệnh gửi đi có Data = `serial(4) + epoch(4) + payload`.

| Cmd | Tên | Payload gửi | Ghi chú |
|---|---|---|---|
| `0x01` | Điều khiển từ xa | 1 byte: `0x01` = ON, `0x00` = OFF | ON: bàn phím trụ bị khoá, chỉ máy tính điều khiển. OFF: trụ chạy thủ công bình thường |
| `0x02` | Cho phép bơm | 1 byte: `0x00` = **cho phép**, `0x01` = không | ⚠️ giá trị **ngược** lệnh 0x01. Chỉ có tác dụng khi 0x01 đang ON. OFF = đóng van và kết thúc lần bơm |
| `0x03` | Đặt số lít | 4 byte u32, **mililít** (150 lít = 150000) | Chỉ có tác dụng khi 0x01 ON |
| `0x04` | Đọc trạng thái | 1 byte loại dữ liệu `0x00` | Luôn dùng được, kể cả khi 0x01 OFF |
| `0x05` | In hoá đơn lần bơm hiện tại | 1 byte `0x00` | Chỉ khi 0x01 ON |
| `0x06` | Đọc trạng thái mở rộng | 1 byte `0x00` | Thêm số tiền, đơn giá, tổng tích luỹ. Phần mềm của hãng dùng lệnh này để hỏi định kỳ |

## 4. Phản hồi

- Lệnh `0x01`, `0x02`, `0x03`, `0x05`: Data = `serial(4) + epoch(4) + status(1)` (đồng hồ và serial lặp lại
  y hệt lệnh gửi). `status = 0x00` là thành công; thất bại: `0x01` (cmd 01), `0x02` (cmd 02), `0x03`
  (cmd 03), `0x05` (cmd 05).
- Lệnh `0x04`: Data 21 byte.

```text
serial(4) | epoch(4) | lít cài đặt(4) | lít đã bơm(4) | số thứ tự lần bơm(4) | status(1)
```

- Lệnh `0x06`: Data 37 byte. ✅ **Thứ tự trường đã xác nhận bằng khung thật** (mục 7):

```text
serial | epoch | lít cài đặt | lít đã bơm | số tiền | đơn giá | tổng lít tích luỹ | tổng tiền tích luỹ | số thứ tự lần bơm | status
  4        4          4            4           4         4              4                  4                    4              1
```

- ✅ **Đơn vị** (suy ra từ dữ liệu thật):
  - lít cài đặt, lít đã bơm, tổng lít tích luỹ: **mililít**;
  - đơn giá: tiền **trên một lít** (23 456 trong dữ liệu thật);
  - số tiền = `floor(ml × đơn giá / 1000)` (cắt xuống, không làm tròn), khớp 17/17 lần bơm;
  - tổng tiền tích luỹ cộng dồn đúng số tiền; tổng lít cộng dồn đúng lượng đã bơm.

- `status` của trụ: `0x00` khởi động, `0x01` chờ, `0x02` đang bơm, `0x03` kết thúc.

| Trạng thái | Lít cài đặt | Lít đã bơm |
|---|---|---|
| Khởi động | 0 | 0 |
| Chờ | X (giá trị cài) | 0 |
| Đang bơm | X | Y (đang chạy) |
| Kết thúc | X | Z (đã bơm) |

## 5. Ví dụ chuẩn dùng làm test

Serial 1234, epoch 1624963336 (`08 F9 DA 60`):

| Lệnh | Khung |
|---|---|
| `0x01` ON | `7E 0B 01 D2 04 00 00 08 F9 DA 60 01 96 7F` |
| `0x02` cho phép | `7E 0B 02 D2 04 00 00 08 F9 DA 60 00 94 7F` |
| `0x03` 150 lít | `7E 0E 03 D2 04 00 00 08 F9 DA 60 F0 49 02 00 2B 7F` |
| `0x04` | `7E 0B 04 D2 04 00 00 08 F9 DA 60 00 92 7F` |
| `0x05` | `7E 0B 05 D2 04 00 00 08 F9 DA 60 00 93 7F` |
| `0x06` | `7E 0B 06 D2 04 00 00 08 F9 DA 60 00 90 7F` |

Tất cả đã có test trong `montech-codec` và đều khớp.

## 6. Cạm bẫy và điểm tài liệu còn thiếu

1. **Giá trị ngược nhau**: lệnh `0x01` `0x01` = ON; lệnh `0x02` `0x00` = cho phép. Dễ gõ nhầm.
2. **Ví dụ CRC sai trong tài liệu**: ví dụ phản hồi lệnh `0x04` ghi CRC `0xBF`, nhưng XOR đúng ra là
   `0xBB`; mọi ví dụ khác đều khớp. Có test `status_example_in_doc_has_a_crc_typo` ghi lại điều này.
   Khung thật (lệnh `0x06`) đều dùng đúng XOR nên **khả năng cao `0xBF` là lỗi đánh máy**; chưa thử lệnh
   `0x04` trên thiết bị.
3. ✅ ~~Thứ tự trường của lệnh `0x06`~~: đã xác nhận (mục 7).
4. ✅ ~~Đơn vị của số tiền, đơn giá, tổng tiền, tổng lít~~: đã xác nhận (mục 4, mục 7).
5. **Tham số đường truyền**: tài liệu không nêu. Phần mềm của hãng đặt mặc định **9600 baud, 8N1**, thời gian
   chờ phản hồi 0,9 giây, hỏi mỗi 1 giây. Dùng làm mặc định.
6. **Không nói** khi nào "kết thúc" được tính, kết quả "kết thúc" được giữ bao lâu, hành vi khi mất điện hay
   mất liên lạc với máy tính. Dữ liệu thật gợi ý trụ **vẫn cho bơm** sau khi kết thúc một lần với giới hạn
   mặc định 50 000 lít (mục 7.3), nên thiết kế phải luôn khoá lại sau mỗi lần bơm.
7. **Epoch** gửi kèm mỗi lệnh: là **giây Unix (UTC)**, bộ số chép lại y hệt trong phản hồi (✅). Vẫn chưa
   rõ bộ số có dùng nó để làm gì (đồng bộ giờ, chống phát lại) hay không.
8. **Phản hồi thành công của lệnh `0x02` (cho phép) giống hệt khung gửi đi.** Cả hai đều là
   `7E 0B 02 <serial> <epoch> 00 94 7F`. Bộ chuyển USB-RS485 nào tự echo (nghe lại chính nó) sẽ tạo ra
   **"phản hồi thành công giả"**. Phần mềm của hãng có cơ chế phát hiện echo (mục 7.3 và
   `docs/06-montech-test-tool.md`).

## 7. Đối chiếu với thiết bị thật

Nguồn: tệp `data/montech.sqlite3` của phần mềm test do hãng cung cấp (bảng `sales`, 17 lần bơm thật ngày
17–18/11/2026, serial 1234, lưu cả khung hex gốc `raw_hex`). Chỉ **đọc**, không chạy phần mềm.

### 7.1 Một khung `0x06` thật

```text
7E 27 06 D2 04 00 00 6F 2F FD 6A 80 F0 FA 02 93 03 00 00 D6 53 00 00 A0 5B 00 00
D6 2E 02 00 43 34 33 00 20 00 00 00 03 DB 7F
```

| Trường | Byte | Giá trị |
|---|---|---|
| Length | `27` | 39 = 1 (Cmd) + 37 (Data) + 1 (CRC) |
| serial | `D2 04 00 00` | 1234 |
| epoch | `6F 2F FD 6A` | 1794977647 (18/11/2026 11:54:07 giờ +07) |
| lít cài đặt | `80 F0 FA 02` | 50 000 000 ml (50 000 lít) |
| lít đã bơm | `93 03 00 00` | 915 ml |
| số tiền | `D6 53 00 00` | 21 462 |
| đơn giá | `A0 5B 00 00` | 23 456 / lít |
| tổng lít tích luỹ | `D6 2E 02 00` | 143 062 ml |
| tổng tiền tích luỹ | `43 34 33 00` | 3 355 715 |
| số thứ tự lần bơm | `20 00 00 00` | 32 |
| status | `03` | kết thúc |
| CRC / Stop | `DB 7F` | XOR hợp lệ |

Cả 17 khung: Start/Stop/Length/CRC đúng; `số tiền = floor(ml × giá / 1000)`; số thứ tự lần bơm trong khung
trùng cột `sale_no`; tổng lít và tổng tiền tăng đúng bằng lượng bơm và số tiền của lần trước (với các lần
liên tiếp).

### 7.2 Phản hồi thành công thật (serial 1234)

| Lệnh | Khung |
|---|---|
| `0x01` ON | `7E 0B 01 D2 04 00 00 2A 0E FD 6A 00 6F 7F` |
| `0x02` cho phép | `7E 0B 02 D2 04 00 00 36 0E FD 6A 00 70 7F` |
| `0x03` đặt lít | `7E 0B 03 D2 04 00 00 36 0E FD 6A 00 71 7F` |
| `0x02` OFF (dừng) | `7E 0B 02 D2 04 00 00 5C 24 FC 6A 00 31 7F` |

### 7.3 Hành vi quan sát được (chưa phải đặc tả của hãng)

1. **Giới hạn lít hoạt động**: cài 2 000 ml hai lần (17:33 và 17:46) → hai lần bơm đều dừng đúng 2 000 ml.
2. **Nhả cò sớm thì kết thúc sớm**: cài 6 000 ml nhưng chỉ bơm 920 ml, vẫn ra trạng thái kết thúc và có
   đủ số liệu.
3. **Có lần bơm khi lít cài đặt còn mặc định 50 000 000 ml** và không có lệnh chuẩn bị nào ngay trước đó:
   lần bơm số 7, 8 (17/11), số 20 lúc 09:29 (18/11, **trước mọi lệnh trong ngày**) và số 22 đến 32. Suy ra:
   - sau khi một lần bơm kết thúc, số lít cài đặt **trở về 50 000 000 ml**;
   - trụ **vẫn cho bơm tiếp** mà không cần lệnh mới (trạng thái "cho phép" và điều khiển từ xa được giữ).
   Điều này **mâu thuẫn** với giả định cũ "chưa đặt lít thì không cho bơm" (`docs/04-architecture.md`). Vì
   vậy việc **khoá sau mỗi lần bơm** và **khoá lúc khởi động** là bắt buộc. Dữ liệu hiện có không cho biết
   `0x02 OFF` có chặn được lâu dài hay không, nên thiết kế không được dựa vào điều đó.
4. **Echo USB-RS485**: xem mục 6.8. Phần mềm của hãng phát hiện và **khoá điều khiển** khi thấy echo.
5. **Số thứ tự lần bơm** tăng đúng 1 mỗi lần (7, 8, 9, 10, rồi 20 đến 32; khoảng trống 11 đến 19 là các lần
   bơm xảy ra khi phần mềm không chạy). Cặp `(serial, số thứ tự)` là khoá duy nhất tự nhiên cho một giao dịch.
6. **Kết quả "Kết thúc" được giữ tới lần bơm mới.** Trên thiết bị thật (18/11/2026, tools/console): ngay sau khi mở khóa
   cho lượt mới, bộ số vẫn báo `Kết thúc` với đúng số lít và số thứ tự của lần bơm **trước** (3,390 L, #35). Vì vậy không
   được coi "Kết thúc" là lượt mới xong; phải so mốc số thứ tự hoặc tổng lít tích luỹ lấy lúc mở khóa.
