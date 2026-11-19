# Tầng: Application

Composition root: nối adapter vào port, điều phối FSM, chạy task nền. Nơi duy nhất biết mọi thứ.

| Crate | Việc | Input | Output |
|---|---|---|---|
| [`edge-service`](edge-service/README.md) | Chương trình chạy trên mini server: nối adapter vào port, điều phối các FSM, chạy các task nền. | Cấu hình cục bộ TỐI THIỂU: địa chỉ server, mã trạm, token, thư mục dữ liệu. (Trụ, cảm biến, cổng COM, máy chấm công đều LẤY TỪ SERVER.) | Event đưa vào các FSM; thực thi Effect: gửi lệnh, phát thông báo, lưu giao dịch, ghi log, đẩy outbox. |

Tầng này được làm I/O. `clippy.toml` ở đây chỉ giữ thiết lập chung.
