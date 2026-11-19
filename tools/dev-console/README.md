# dev-console

**Công cụ dev** (Tauri): cửa sổ desktop để **xem và kiểm tra** hệ thống khi đang phát triển. **Không phải mã chạy thật**, không
triển khai lên mini server.

**Thư mục:** `tools/dev-console/`  ·  **Workspace riêng:** `src-tauri/Cargo.toml` có `[workspace]` riêng, `Cargo.lock` và `target/`
riêng. Nhờ vậy `cargo test`, `cargo clippy`, `.\scripts\check.ps1` của dự án **không** phải biên dịch Tauri.

## Input
- **Chế độ giả lập:** kịch bản do bạn bấm trên giao diện: credential giả, bóp cò giả, tua thời gian. Chạy lõi (`station-core`, các FSM)
  và bản giả (`station-testkit`) ngay trong app, không cần service nào chạy.
- **Chế độ nối service thật (sau này):** luồng quan sát từ `edge-service` (xây với feature `debug`).

## Output
Trên giao diện (`ui/`):
- Mỗi trụ (3 trụ): trạng thái `pump-fsm`, `pairing-fsm`, thời gian còn lại (60 s, 20 s).
- Dòng **Event vào, Effect ra** của các FSM.
- **Khung RS-485** gửi và nhận (hex), theo từng trụ.
- Dữ liệu: `station_config`, `session_event`, `auth_log`, `outbox`, `terminal_sync`.

## Không làm
- Điều khiển cột bơm thật (chỉ **quan sát**; điều khiển chỉ trong chế độ giả lập).
- Chứa logic nghiệp vụ. Mọi logic ở `crates/`; công cụ này chỉ gọi và hiển thị.
- Được `crates/` phụ thuộc vào (hướng phụ thuộc chỉ đi một chiều: công cụ dev → crates).
- Chạy cùng tiến trình với `edge-service`.

## Chạy

Cần Windows 11 (đã có WebView2). Không cần `tauri-cli`:

```powershell
cd tools\dev-console\src-tauri
cargo run
```

Lần đầu build lâu (tải và biên dịch nhiều thư viện, vài phút). Giao diện ở `ui/` được nhúng lúc biên dịch, nên **sửa `ui/` thì chạy
lại `cargo run`**. (Muốn tải lại nóng thì cài `tauri-cli` rồi dùng `cargo tauri dev` với `devUrl`: chưa thiết lập.)

## Cấu trúc

```text
tools/dev-console/
├── README.md
├── ui/                    giao diện (HTML thuần, không cần npm)
│   └── index.html         khung các khu vực: trụ, event/effect, RS-485, dữ liệu, giả lập
└── src-tauri/
    ├── Cargo.toml         workspace riêng; phụ thuộc crate dự án bằng đường dẫn
    ├── build.rs  tauri.conf.json  icons/
    └── src/main.rs        raw: mới có lệnh `ping` để thử cầu nối giao diện <-> Rust
```

## Việc cần làm (bạn tự triển khai)
- [ ] Lệnh Tauri để lấy trạng thái các trụ (chế độ giả lập trước).
- [ ] Bật `features = ["serde"]` ở các FSM khi chúng có code, để gửi kiểu của lõi sang giao diện.
- [ ] Bỏ chú thích các phụ thuộc trong `src-tauri/Cargo.toml` (`pump-fsm`, `pairing-fsm`, `station-testkit`) khi cần.
- [ ] Nối luồng quan sát từ `edge-service` (feature `debug`, xem `crates/app/edge-service/src/debug_bus.rs`).

## Ghi chú
- Kiểu của lõi gửi sang giao diện cần `serde::Serialize`. `station-core` đã có feature `serde` (mặc định tắt, công cụ này bật).
- Không có `[lints] workspace = true` ở đây: công cụ dev không bị luật lint và ranh giới của `crates/`.
- Thư mục `target/` và `gen/` của công cụ này nằm trong `.gitignore`.
