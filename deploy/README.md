# deploy/

Đưa `edge-service` lên mini server tại trạm: file chạy, cấu hình, dữ liệu, dịch vụ tự khởi động lại. Có cả Windows và Linux.

> **Hướng dẫn từng bước, có hình và bảng xử lý sự cố:** mở [`docs/huong-dan-trien-khai.html`](../docs/huong-dan-trien-khai.html) (từ cấp khóa trên admin đến cài, kiểm tra, dùng dev-console, đổi khóa, cập nhật, gỡ). File này là bản tra cứu nhanh.

**Nguyên tắc:** cấu hình tách khỏi file chạy, dữ liệu tách khỏi file chạy. Cập nhật phần mềm chỉ thay file chạy, không bao giờ xóa cấu hình hay dữ liệu. Quay lại bản cũ bằng một lệnh.

## Build gói cài đặt

Làm trên máy build, một lệnh ra gói gồm file chạy và script cài (xem mục "Build gói cài đặt" trong trang hướng dẫn):

```powershell
.\scripts\build-release.ps1              # Windows: dist\fuel-station-package(.zip)
```

```bash
./scripts/build-release.sh               # Linux: dist/fuel-station-package(.tar.gz), build trên máy Linux
```

Không build chéo hệ điều hành. Thêm `-SkipConsole` / `--skip-console` nếu chỉ cần dịch vụ.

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
| **Dev-console** (cài riêng) | `C:\Program Files\FuelStation Console\dev-console.exe` | `/opt/fuel-station-console/dev-console` |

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

Các khóa bắt buộc: `server_url`, `token` (khóa API của trạm), `data_dir`. Khóa `station_id` của bản cũ không còn dùng (trạm do khóa API quyết định); dòng này còn trong tệp thì được bỏ qua. Khi chạy thật phải có `cloud = http` (mặc định là `mock`, dữ liệu giả).

- **Token là bí mật:** không đưa vào git. Truyền bằng biến môi trường `EDGE_TOKEN` hoặc nhập khi script hỏi, không gõ vào dòng lệnh để khỏi lọt lịch sử lệnh. Tệp thật có quyền hạn chế: Windows chỉ Administrators và SYSTEM, Linux `640 root:fuelstation`.
- **Không có trụ, cổng COM hay máy chấm công trong tệp này.** Những thứ đó lấy từ server. Chạy trên Linux thì tên cổng COM đặt trên trang admin phải theo kiểu Linux (`/dev/ttyUSB0`, `/dev/ttyS0`), không phải `COM7`.
- Chạy thật nên dùng `https` cho `server_url` (token đi kèm mọi yêu cầu lên server).

## Cấp và đổi khóa API của trạm

Mỗi trạm xăng có một khóa API riêng. Khóa do **trang admin** cấp, không nằm trong git và server chỉ giữ bản băm.

1. Trên admin, vào **Trạng thái trạm & Đồng bộ**, bấm **Cấp khóa** (hoặc **Cấp lại**) ở hàng của trạm. Chỉ ADMIN thấy các nút này. Khóa hiện đúng **một lần**, hãy sao chép ngay.
2. SSH hoặc Remote Desktop vào mini server rồi chạy lệnh đặt khóa. Lệnh hỏi khóa (không hiện ra màn hình, không lọt lịch sử lệnh), chỉ sửa đúng dòng `token` trong `edge.conf`, giữ nguyên quyền tệp, rồi khởi động lại dịch vụ:

```bash
sudo ./deploy/linux/install.sh set-token
```

```powershell
.\deploy\windows\install.ps1 -Action set-token
```

3. Trang Trạng thái trạm báo **Online** là xong.

Lưu ý khi **cấp lại**: khóa cũ mất hiệu lực ngay, nên từ lúc bấm đến lúc đặt khóa mới trạm mất kết nối với server. Thiết bị vẫn an toàn: giao dịch nằm trong hàng đợi của trạm và tự gửi bù khi kết nối lại. **Thu hồi** đặt trạm sang ngừng hoạt động. Mọi lần cấp, cấp lại, thu hồi đều ghi vào Nhật ký thao tác (không ghi khóa).

Trạm mới: cài lần đầu thì script **tự hỏi** khóa (xem mục "Cài lần đầu" ngay dưới), không cần truyền sẵn.

## Cài lần đầu: script tự hỏi

Gói cài đặt **không chứa khóa nào** (không có `edge.conf` kèm theo). Chạy script không tham số thì nó hỏi mọi thứ còn thiếu **trước khi đụng vào máy**, bấm Hủy là không thay đổi gì:

1. **Địa chỉ server, mã trạm, khóa API** (khi chưa có `edge.conf`). Khóa nhập vào ô che ký tự.
2. **Có cài kèm Fuel Station Console (dev-console) hay không.** Mặc định là **có**. Bản console cài vào thư mục riêng bằng `install-console`, lỗi ở bước này không làm hỏng việc cài dịch vụ.

| Máy | Cách hỏi |
|---|---|
| Windows có giao diện | cửa sổ "Cài đặt Fuel Station Edge" (bấm đúp `install.ps1` hoặc chạy không tham số) |
| Windows không giao diện (SSH, Server Core) | hỏi trong cửa sổ lệnh |
| Linux có terminal | hỏi trong terminal |
| Linux chạy từ desktop (không terminal, có `zenity`) | cửa sổ zenity |

Không muốn bị hỏi (tự động hóa): truyền đủ tham số và thêm `-Console yes|no -NoPrompt` (Windows) hoặc `--console yes|no --no-prompt` (Linux). Thiếu thông tin bắt buộc thì script báo lỗi thay vì hỏi.

## Windows

Cần PowerShell chạy bằng quyền Administrator và [NSSM](https://nssm.cc) trong `PATH` (hoặc truyền `-NssmPath`). `edge-service` là chương trình dòng lệnh, không tự nói chuyện với Windows Service, nên cần NSSM bọc.

```powershell
# Cài lần đầu: chạy không tham số, hiện cửa sổ hỏi server, mã trạm, khóa API và có cài dev-console không (mặc định có)
.\deploy\windows\install.ps1 -ExePath .\edge-service.exe

# Cài lần đầu không hỏi (tự động hóa); token lấy từ $env:EDGE_TOKEN
$env:EDGE_TOKEN = '<khóa API của trạm>'
.\deploy\windows\install.ps1 -ExePath .\edge-service.exe -ServerUrl https://server.example.com -Console yes -NoPrompt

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
# Cài lần đầu: hỏi server, mã trạm, khóa API và có cài dev-console không (mặc định có)
sudo ./deploy/linux/install.sh install --exe ./edge-service

# Cài lần đầu không hỏi (tự động hóa)
export EDGE_TOKEN='<khóa API của trạm>'
sudo -E ./deploy/linux/install.sh install --exe ./edge-service --server-url https://server.example.com --console yes --no-prompt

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

## Dev-console trên máy trạm (cài riêng, cập nhật riêng)

Dev-console là ứng dụng xem và hỗ trợ (Tauri), **tách hẳn khỏi dịch vụ**: thư mục khác, script khác. Cập nhật bên này không dừng hay đụng tới dịch vụ, cập nhật dịch vụ cũng không động tới dev-console.

| | Dịch vụ `edge-service` | Dev-console |
|---|---|---|
| Script | `install.ps1` / `install.sh` | `install-console.ps1` / `install-console.sh` |
| Khi cập nhật | dừng rồi khởi động lại dịch vụ | không dừng gì; chỉ cần đóng app nếu đang mở (hoặc `-CloseRunning`, `--close-running`) |
| Bản cũ | `edge-service.prev` | `dev-console.prev` |
| Quay lại | `-Action rollback` / `rollback` | `-Action rollback` / `rollback` |

```powershell
# Windows (PowerShell chạy bằng Administrator)
.\deploy\windows\install-console.ps1 -ExePath .\dev-console.exe          # cài hoặc cập nhật
.\deploy\windows\install-console.ps1 -Action rollback
.\deploy\windows\install-console.ps1 -Action uninstall
```

```bash
# Linux
sudo ./deploy/linux/install-console.sh install --exe ./dev-console           # cài hoặc cập nhật
sudo ./deploy/linux/install-console.sh rollback
sudo ./deploy/linux/install-console.sh uninstall
```

Không bắt buộc cài trên máy trạm: dev-console chỉ xem DB và ra lệnh qua tệp, dùng khi cần hỗ trợ (cài lên máy trạm hoặc Remote Desktop vào). Windows tạo lối tắt "Fuel Station Console" ở Start Menu; Linux tạo lệnh `fuel-station-console` và mục trong menu ứng dụng (cần webkit2gtk 4.1, GTK 3 và một phiên desktop). Khi dịch vụ đã đăng ký với hệ điều hành, nút Bật dịch vụ gọi `sc start` hoặc `systemctl start` thay vì tự chạy `edge-service`, nên nhật ký, quyền và cơ chế tự chạy lại đúng như chạy thật. Dev-console yêu cầu đăng nhập bằng tài khoản server (ADMIN hoặc IT), phiên chỉ nằm trong bộ nhớ.

**Hai bên chỉ chung một "hợp đồng":** `edge.conf`, các tệp cờ trong `data_dir` (`edge.pid`, `stop.flag`, `sync.flag`, `service.log`) và schema của `edge.db` (dev-console chỉ đọc). Khi bản mới của dịch vụ **đổi schema** (thêm hoặc đổi cột), dev-console cũ có thể lỗi ở màn hình đọc cột đó. Vì vậy sau khi cập nhật dịch vụ, hãy cập nhật dev-console theo, và ghi chú trong ghi chú phát hành nếu có đổi schema.

## Chưa làm

- Gói phát hành tự động (CI build `edge-service` và `dev-console` cho Windows, Linux).
- Cập nhật từ xa; hiện cập nhật là chép file chạy mới rồi chạy lại script.
- Chưa thử trên máy thật: script Windows và Linux mới kiểm tra cú pháp, chưa chạy cài đặt thật.
