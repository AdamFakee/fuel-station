# deploy/

Đưa `edge-service` lên mini server tại trạm: file chạy, cấu hình, dữ liệu, dịch vụ tự khởi động lại. Có cả Windows và Linux.

**Nguyên tắc:** cấu hình tách khỏi file chạy, dữ liệu tách khỏi file chạy. Cập nhật phần mềm chỉ thay file chạy, không bao giờ xóa cấu hình hay dữ liệu. Quay lại bản cũ bằng một lệnh.

## Bố cục cố định

Một chỗ cố định cho mỗi thứ, để dịch vụ, dev-console và script cài đặt luôn nhìn cùng một tệp, không phải chọn tay.

| | Windows | Linux |
|---|---|---|
| File chạy | `C:\Program Files\FuelStation\edge-service.exe` | `/opt/fuel-station/edge-service` |
| Bản cũ (để quay lại) | `edge-service.exe.prev` cùng thư mục | `edge-service.prev` cùng thư mục |
| **Cấu hình** | `C:\ProgramData\FuelStation\edge.conf` | `/etc/fuel-station/edge.conf` |
| **Dữ liệu** (`data_dir`) | `C:\ProgramData\FuelStation\data` | `/var/lib/fuel-station` |
| Nhật ký | `<data_dir>\service.log` | `<data_dir>/service.log` (và `journalctl -u fuel-station-edge`) |
| Dịch vụ | Windows Service `FuelStationEdge` (qua NSSM) | unit systemd `fuel-station-edge` |

Trong thư mục dữ liệu có `edge.db`, `edge.pid`, `stop.flag`, `sync.flag`, `service.log`.

### Cách `edge-service` và dev-console tìm `edge.conf`

Chỉ cần biết **một thứ là `edge.conf`**. Từ đó `data_dir` cho ra `edge.db`, `edge.pid`, `stop.flag`, `sync.flag`, không còn bước chọn DB.

Thứ tự tìm (giống nhau ở cả hai chương trình):

1. Tham số dòng lệnh: `edge-service <đường dẫn>` hoặc `dev-console --conf <đường dẫn>`.
2. Biến môi trường `EDGE_CONF`.
3. Tệp mặc định của máy (bảng trên). Riêng `edge-service` còn nhận `edge.conf` ở thư mục hiện tại (tiện khi dev).
4. Riêng dev-console: thư mục `dev/` của dự án (chỉ có trên máy dev).

Không thấy thì màn đăng nhập của dev-console hiện nút "Chọn tệp edge.conf" và nhớ lựa chọn cho lần sau.

## File cấu hình prod

Mẫu: [`edge.conf.example`](edge.conf.example). Script cài đặt tự tạo tệp thật từ tham số, không cần chép tay.

Các khóa bắt buộc: `server_url`, `station_id`, `token`, `data_dir`. Khi chạy thật phải có `cloud = http` (mặc định là `mock`, dữ liệu giả).

- **Token là bí mật:** không đưa vào git. Truyền bằng biến môi trường `EDGE_TOKEN` hoặc nhập khi script hỏi, không gõ vào dòng lệnh để khỏi lọt lịch sử lệnh. Tệp thật có quyền hạn chế: Windows chỉ Administrators và SYSTEM, Linux `640 root:fuelstation`.
- **Không có trụ, cổng COM hay máy chấm công trong tệp này.** Những thứ đó lấy từ server. Chạy trên Linux thì tên cổng COM đặt trên trang admin phải theo kiểu Linux (`/dev/ttyUSB0`, `/dev/ttyS0`), không phải `COM7`.
- Chạy thật nên dùng `https` cho `server_url` (token đi kèm mọi yêu cầu lên server).

## Windows

Cần PowerShell chạy bằng quyền Administrator và [NSSM](https://nssm.cc) trong `PATH` (hoặc truyền `-NssmPath`). `edge-service` là chương trình dòng lệnh, không tự nói chuyện với Windows Service, nên cần NSSM bọc.

```powershell
# Cài lần đầu (token lấy từ $env:EDGE_TOKEN hoặc được hỏi)
$env:EDGE_TOKEN = '<khóa API của trạm>'
.\deploy\windows\install.ps1 -ExePath .\edge-service.exe -ServerUrl https://server.example.com -StationId TRAM-01

# Cập nhật file chạy (giữ nguyên cấu hình, dữ liệu)
.\deploy\windows\install.ps1 -ExePath .\edge-service.exe

# Quay lại bản cũ
.\deploy\windows\install.ps1 -Action rollback

# Gỡ dịch vụ (giữ lại cấu hình, dữ liệu; thêm -PurgeData để xóa hết)
.\deploy\windows\install.ps1 -Action uninstall
```

Script đặt cho dịch vụ: tự chạy cùng Windows, tự chạy lại sau 5 giây khi lỗi, **thoát mã 0 thì dừng hẳn** (dừng êm bằng `stop.flag` hoặc nút Dừng của dev-console không bị bật lại), dừng bằng Ctrl+C với 30 giây để khóa van các trụ, nhật ký vào `service.log` (tự xoay vòng khi quá 10 MB).

Dev-console chạy bằng quyền Administrator để đọc `edge.conf` (tệp có token chỉ Administrators đọc được).

## Linux (systemd)

```bash
# Cài lần đầu
export EDGE_TOKEN='<khóa API của trạm>'
sudo -E ./deploy/linux/install.sh install --exe ./edge-service --server-url https://server.example.com --station-id TRAM-01

# Cập nhật file chạy (giữ nguyên cấu hình, dữ liệu)
sudo ./deploy/linux/install.sh install --exe ./edge-service

# Quay lại bản cũ
sudo ./deploy/linux/install.sh rollback

# Gỡ dịch vụ (giữ lại cấu hình, dữ liệu; thêm --purge-data để xóa hết)
sudo ./deploy/linux/install.sh uninstall
```

Script tạo người dùng hệ thống `fuelstation` (không đăng nhập được), thêm vào nhóm `dialout` để mở cổng COM, và cài unit systemd: tự chạy cùng máy, `Restart=on-failure` (thoát mã 0 do dừng êm thì không chạy lại), `SIGTERM` để khóa van các trụ trước khi thoát (chờ tối đa 30 giây).

**Cho kỹ thuật viên dùng dev-console trên Linux:** thêm họ vào nhóm `fuelstation`:

```bash
sudo usermod -aG fuelstation <tên-người-dùng>   # đăng nhập lại để có hiệu lực
```

Nhóm này cho phép đọc `edge.conf`, ghi `stop.flag` và `sync.flag` vào thư mục dữ liệu, và (nhờ luật polkit `50-fuel-station.rules`) bật hoặc dừng đúng dịch vụ `fuel-station-edge` mà không cần `sudo`. Nhật ký vào `service.log` cần systemd 240 trở lên.

## Dev-console trên máy trạm

Không bắt buộc cài. Nó chỉ xem DB và ra lệnh qua tệp, dùng khi cần hỗ trợ từ xa (cài lên máy trạm hoặc Remote Desktop vào). Khi dịch vụ đã đăng ký với hệ điều hành, nút Bật dịch vụ gọi `sc start` / `systemctl start` thay vì tự chạy file `edge-service`, nên nhật ký, quyền và cơ chế tự chạy lại đúng như chạy thật. Muốn có sẵn trên máy trạm thì truyền `-DevConsolePath` cho script Windows.

Dev-console yêu cầu đăng nhập bằng tài khoản server (ADMIN hoặc IT), phiên chỉ nằm trong bộ nhớ.

## Chưa làm

- Gói phát hành tự động (CI build `edge-service` và `dev-console` cho Windows, Linux).
- Cập nhật từ xa; hiện cập nhật là chép file chạy mới rồi chạy lại script.
- Chưa thử trên máy thật: script Windows và Linux mới kiểm tra cú pháp, chưa chạy cài đặt thật.
