# dev-console

**Công cụ dev** (Tauri): cửa sổ desktop để **sửa danh mục**, **đẩy người xuống máy chấm công**, **thử thiết bị** và **xem DB** khi đang
phát triển. **Không phải mã chạy thật**, không triển khai lên mini server.

**Thư mục:** `tools/dev-console/`  ·  **Workspace riêng:** `src-tauri/Cargo.toml` có `[workspace]` riêng, `Cargo.lock` và `target/`
riêng. Nhờ vậy `cargo test`, `cargo clippy`, `.\scripts\check.ps1` của dự án **không** phải biên dịch Tauri.

## Ý tưởng: tệp catalog thay cho server
Hệ thống thật lấy danh mục (trụ, bộ số, máy chấm công, tài xế, xe, thẻ, mặt) từ **server**. Khi dev chưa có server, công cụ này sửa
một **tệp catalog JSON** (định dạng ở `crates/adapters/adapter-cloud-http/src/catalog.rs`). `edge-service` đọc đúng tệp đó qua
`FileMasterData` khi cấu hình có `catalog_file`:

```text
dev-console  --sửa-->  catalog.json  --FileMasterData-->  edge-service (sync, topology, terminal_sync)  -->  máy chấm công
```

Nên mọi thứ chạy qua **đường đồng bộ thật** (không đường tắt): sửa catalog, bấm Lưu, tối đa 60 giây sau `edge-service` tự đẩy xuống máy.
Mỗi lần Lưu tăng `revision` (cursor của nguồn danh mục) và tăng `version` đúng chỗ đã sửa.

## Làm được gì
| Tab | Chức năng |
|---|---|
| **Dịch vụ** | Điều khiển `edge-service` THẬT: **Bật dịch vụ** (tự build nếu chưa có tệp chạy), **Dừng êm** (khóa van các trụ trước khi thoát), **Khởi động lại**, trạng thái (PID, ai bật, chế độ server thật hay giả), **nhật ký trực tiếp**, **Kiểm tra kết nối** tới backend (tới được không, khóa API hợp lệ không, còn bao nhiêu thay đổi danh mục chưa kéo), outbox (chờ gửi, đã gửi, hỏng) với nút **Gửi lại**. Cần `cloud = http` trong `edge.conf` (mẫu: `dev/edge-local.conf`). |
| **Dashboard** | Đọc DB của `edge-service` (chỉ đọc, tự làm mới 3 giây): giao dịch và lượng hôm nay, phiên đang chạy, từng trụ (trạng thái phiên mới nhất, lượt và lít hôm nay, cổng COM, máy chấm công), đồng bộ xuống máy, outbox, quẹt bị từ chối. |
| **Phiên đổ** | Danh sách phiên (lọc theo trụ, trạng thái) và **chi tiết**: tài xế, xe, thẻ đã dùng, mốc thời gian, giao dịch (lượng, số lần bơm, khung hex gốc, tổng tích lũy), dòng thời gian đổi trạng thái kèm số giây giữa các bước, nhật ký xác thực của phiên. |
| **Trạm** | Trụ (tên, ghi chú, bật/tắt), bộ số Montech (serial, cổng COM có gợi ý từ máy, baud), máy chấm công (mã, IP, cổng, https, tài khoản, mật khẩu). Nút **Thử kết nối** (đọc `deviceInfo`: kiểu máy, firmware, serial; báo sai mật khẩu), **Phát tiếng bíp**, **Đọc trạng thái bộ số** (chỉ đọc, qua RS-485). **Tạo mẫu 3 trụ**. |
| **Người & xe** | Tài xế và xe với đủ trường: loại, mã (`employeeNo`), tên, biển số, trạng thái (hoạt động, bị cấm, ngừng), hiệu lực từ/đến. Danh sách thẻ, khuôn mặt (chọn ảnh, xem trước, cảnh báo ảnh quá 200 KB hoặc không phải JPEG), vân tay (chỉ lưu, chưa đẩy xuống máy), thu hồi. **Đẩy xuống máy** đã chọn hoặc **gỡ khỏi máy**, kèm bảng kết quả từng bước từng máy. |
| **Cấu hình edge** | Soạn `edge.conf` (server, mã trạm, token, thư mục dữ liệu, `catalog_file`, hạn mức, nhịp, múi giờ). |
| **Dữ liệu (DB)** | Mở DB của `edge-service` **chỉ đọc**: số lượng, trạng thái `terminal_sync` và lỗi, phiên đổ, giao dịch, nhật ký xác thực gần đây. |

Luật đẩy (ở `src-tauri/src/logic.rs`, có test): người trước, rồi thẻ, rồi mặt; thẻ và mặt đã thu hồi thì xóa khỏi máy; người **bị cấm
hoặc ngừng** thì gỡ khỏi máy (không để máy báo hợp lệ cho người đã cấm); gỡ theo thứ tự ngược (mặt, thẻ, người). Một bước lỗi dừng các
bước còn lại **trên máy đó**, các máy khác vẫn chạy. Ảnh mặt được đọc từ đường dẫn tệp qua URL `file:` (`UreqImageFetcher`).

## MCP: để Claude điều khiển công cụ này
`src-tauri/src/bin/dev_mcp.rs` là máy chủ MCP (stdio) dùng chung `ops` với giao diện. Đã đăng ký trong `.mcp.json` ở gốc dự án (tên `fuel-station-dev`); build: `cd tools\dev-console\src-tauri; cargo build --bin dev_mcp`.
Công cụ: `catalog_get`, `catalog_set`, `person_upsert`, `person_remove_from_catalog`, `card_number`, `terminal_test`, `terminal_beep`, `person_push`, `person_remove_from_terminals`, `pump_read_status`, `serial_ports`, `edge_conf_get`, `edge_conf_set`, `dashboard`, `sessions`, `session_detail`, `db_overview`.

## Dữ liệu dev đã dựng (thư mục `dev/`, không commit)
- `dev/catalog.json`: Trụ 1 (Montech serial 1234, COM7, 9600; máy chấm công T1 `192.168.1.101` **chưa có mật khẩu, cần sửa cho đúng**), tài xế DRV0001 Bùi Đình Tuấn và DRV0002 Nguyễn Trường (mặt từ `Downloads`), xe VEH0001 và VEH0002.
- Số thẻ xe viết theo cách máy chấm công báo `cardNo`: thập phân, byte đầu là byte thấp (`79:7F:3B:E6` thành `3862658937`). Công cụ MCP `card_number` (hoặc `logic::card_number`) đổi UID sang số thẻ.
- `dev/edge.conf` và `dev/data/edge.db`: chạy `cargo run -p edge-service -- dev\edge.conf`.

## Không làm
- Điều khiển cột bơm thật (chỉ **đọc** trạng thái bộ số).
- Chứa logic nghiệp vụ của hệ thống. Công cụ chỉ gọi lại adapter và crate của dự án.
- Được `crates/` phụ thuộc vào (hướng phụ thuộc chỉ đi một chiều: công cụ dev → crates).
- Chạy cùng tiến trình với `edge-service`.

## Chạy

Cần Windows 11 (đã có WebView2). Không cần `tauri-cli`:

```powershell
cd tools\dev-console\src-tauri
cargo run
```

Lần đầu build lâu (vài phút). Giao diện ở `ui/` được nhúng lúc biên dịch, nên **sửa `ui/` thì chạy lại `cargo run`**.

Cách dùng với `edge-service`:
1. Mở dev-console, **Tạo mới…** catalog (ví dụ `D:\fuel-station\dev\catalog.json`), thêm trụ, người, xe, rồi **Lưu catalog**.
2. Trong tệp cấu hình của `edge-service` thêm `catalog_file = D:\fuel-station\dev\catalog.json` (xem README của `edge-service`).
3. Sửa tiếp trong dev-console, **Lưu**: `edge-service` thấy ở lần đồng bộ kế tiếp. Tab **Dữ liệu** để xem kết quả.

Muốn đẩy ngay không chờ: chọn người, chọn máy, bấm **Đẩy người này xuống** (đi thẳng tới máy, không qua `edge-service`).

## Cấu trúc

```text
tools/dev-console/
├── README.md
├── package.json           Vite + React 19 + Tailwind v4 frontend
├── vite.config.ts         build ra thư mục ui/
├── src/
│   ├── App.tsx            giao diện React 7 tab (Dịch vụ, Dashboard, Phiên đổ, Trạm, Người & xe, DB, Cấu hình)
│   ├── globals.css        Tailwind v4 theme + dark/light variables chuyển từ admin web
│   ├── components/        base components (Button, Input, Badge, Card, Table, Dialog, StatCard, StatusBadge...)
│   └── lib/               tiện ích cn, format, clipboard
├── ui/                    thư mục nhúng vào Tauri binary lúc build
│   ├── index.html         tệp SPA đã build từ Vite
│   ├── index.legacy.html  bản HTML/JS thuần cũ (dự phòng)
│   └── assets/            CSS và JS đã bundle
└── src-tauri/
    ├── Cargo.toml         workspace riêng; phụ thuộc crate dự án bằng đường dẫn
    ├── build.rs  tauri.conf.json  icons/
    └── src/
        ├── main.rs        các lệnh Tauri: nối giao diện với adapter (catalog, đẩy/gỡ người, thử máy, đọc bộ số, DB)
        ├── lib.rs         `logic` và `ops`, dùng chung cho Tauri và MCP
        ├── ops.rs         thao tác: catalog, thiết bị, edge.conf, dashboard, phiên đổ
        ├── bin/dev_mcp.rs máy chủ MCP
        └── logic.rs       phần thuần có test: kế hoạch đẩy/gỡ, số thẻ, tăng version, địa chỉ máy, đọc deviceInfo, cảnh báo ảnh, lưu catalog
```

Kiểm thử phần logic: `cd tools\dev-console\src-tauri; cargo test`.

## Chưa kiểm chứng
- **Đẩy xuống máy thật:** adapter `adapter-hikvision` chưa chạy trên máy thật (tên phần multipart của `FDSetUp`, trường `employeeNo`).
  Đây chính là công cụ để thử lần đầu: nếu máy từ chối, bảng kết quả hiện lý do.
- **Vân tay:** chưa có cách đẩy mẫu vân tay qua ISAPI, nên chỉ lưu trong catalog.

## Ghi chú
- Mật khẩu máy chấm công lưu **nguyên văn** trong tệp catalog (tệp dev). Đừng để tệp này vào kho mã.
- Kiểu của lõi gửi sang giao diện cần `serde::Serialize`.
- Không có `[lints] workspace = true` ở đây: công cụ dev không bị luật lint và ranh giới của `crates/`.
