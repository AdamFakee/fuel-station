# deploy/

Cách đưa `edge-service` lên mini server (file chạy, cấu hình, dữ liệu, dịch vụ tự khởi động lại).

**Chưa làm.** Sẽ viết khi `edge-service` có thể chạy. Điều cần chốt trước:

- Hệ điều hành mini server (Linux dùng systemd, Windows dùng Windows Service).
- Đường dẫn: file chạy, `config.toml`, thư mục dữ liệu SQLite, log. Nguyên tắc: **cấu hình tách khỏi file chạy, dữ liệu tách khỏi file chạy**, cập nhật phần mềm không được xóa dữ liệu.
- Cách quay lại bản cũ bằng một lệnh.
