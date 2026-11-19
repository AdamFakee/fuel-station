# Triển khai lên Mini Server

> Trạng thái: **khung chuẩn bị sẵn**. Service hiện mới chạy được bản demo với bộ giả lập; chưa có
> transport serial thật, SQLite, hay đọc file cấu hình. Thư mục này ghi sẵn cách bố trí để khi làm xong
> thì triển khai đúng chuẩn. Các file mẫu đánh dấu rõ phần nào là "dự kiến".

## Bố trí thư mục trên Mini Server

### Linux (khuyến nghị cho máy chạy 24/7, không màn hình)

```text
/opt/fuel-station/
├── bin/
│   ├── edge-service            bản đang chạy (liên kết tới bản có số phiên bản)
│   └── edge-service-0.1.0      các bản đã triển khai (giữ 2-3 bản gần nhất để quay lại)
/etc/fuel-station/
└── config.toml                 cấu hình (xem config.example.toml)
/var/lib/fuel-station/          dữ liệu: SQLite, hàng đợi đồng bộ (cập nhật phần mềm KHÔNG đụng chỗ này)
/var/log/fuel-station/          log (hoặc dùng journald)
```

### Windows

```text
C:\FuelStation\
├── bin\        edge-service.exe
├── config\     config.toml
├── data\       SQLite, hàng đợi
└── logs\
```

## Các bước (Linux)

1. **Build** trên máy dev: `cargo build --release -p edge-service` → `target/release/edge-service`.
   (Cùng hệ điều hành và kiến trúc với Mini Server. Khác nhau thì cần build chéo, làm ở GĐ7.)
2. **Tạo người dùng riêng** (không chạy bằng root), cho phép dùng cổng serial:
   ```bash
   sudo useradd --system --home /var/lib/fuel-station --shell /usr/sbin/nologin fuel
   sudo usermod -aG dialout fuel
   ```
3. **Copy file**:
   ```bash
   sudo mkdir -p /opt/fuel-station/bin /etc/fuel-station /var/lib/fuel-station
   sudo install -m 0755 edge-service /opt/fuel-station/bin/edge-service-0.1.0
   sudo ln -sfn /opt/fuel-station/bin/edge-service-0.1.0 /opt/fuel-station/bin/edge-service
   sudo install -m 0640 -o root -g fuel config.example.toml /etc/fuel-station/config.toml
   sudo chown fuel:fuel /var/lib/fuel-station
   ```
4. **Cài service**:
   ```bash
   sudo cp fuel-edge.service /etc/systemd/system/
   sudo systemctl daemon-reload
   sudo systemctl enable --now fuel-edge
   ```
5. **Kiểm tra**: `systemctl status fuel-edge`, `journalctl -u fuel-edge -f`.
6. **Quay về bản cũ** nếu bản mới lỗi:
   ```bash
   sudo ln -sfn /opt/fuel-station/bin/edge-service-<bản-cũ> /opt/fuel-station/bin/edge-service
   sudo systemctl restart fuel-edge
   ```

## Windows

Có hai cách chạy nền, chọn khi tới GĐ7:

- Viết service bằng crate `windows-service` (chuẩn, tự khởi động lại được), hoặc
- Bọc bằng công cụ như NSSM. Ví dụ: `nssm install FuelEdge C:\FuelStation\bin\edge-service.exe`.

Cần cấu hình tự khởi động khi bật máy, tự chạy lại khi lỗi, và chạy bằng tài khoản không phải quản trị.

## Checklist nghiệm thu tại trạm

- [ ] Khởi động lại Mini Server: service tự chạy, cột bơm **khoá**.
- [ ] Rút điện Mini Server giữa lúc đang bơm: ghi nhận trạng thái trụ.
- [ ] Rút cáp RS-485 giữa lúc đang bơm: có cảnh báo, trụ xử lý đúng như đã thoả thuận.
- [ ] Mất Internet 1 giờ: vẫn đổ được; khi có lại, giao dịch tự đồng bộ, không trùng, không mất.
- [ ] Bơm bằng bàn phím tại trụ (ngoài hệ thống): có cảnh báo và bị khoá lại.
- [ ] Cuối ngày: tổng lít tích luỹ của trụ khớp tổng giao dịch đã ghi.
- [ ] Có UPS, mất điện ngắn vẫn chạy.
