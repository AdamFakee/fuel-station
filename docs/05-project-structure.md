# Cấu trúc dự án, quy ước và quy trình làm việc

## 1. Cây thư mục

```text
fuel-station/
├── Cargo.toml              Workspace gốc: liệt kê crate, phiên bản dùng chung, dependency chung
├── Cargo.lock              Khoá phiên bản thư viện (commit vào git)
├── rust-toolchain.toml     Ghim toolchain "stable" + rustfmt, clippy, rust-src
├── rustfmt.toml            Quy ước định dạng (max_width = 100)
├── .editorconfig           Quy ước soạn thảo (utf-8, xuống dòng, thụt lề)
├── .gitignore
├── .vscode/                Cấu hình cho Antigravity / VS Code (rust-analyzer chạy clippy khi lưu)
├── README.md               Cổng vào: cách chạy, bản đồ thư mục
│
├── crates/                 MÃ CHẠY THẬT của dự án (mỗi thư mục con là một crate)
│   ├── montech-codec/      Lớp 1, logic thuần: byte <-> lệnh/phản hồi Montech
│   ├── pump-fsm/           Lớp 1, logic thuần: máy trạng thái một cột bơm
│   ├── montech-sim/        Công cụ: bộ số giả lập để phát triển và test
│   └── edge-service/       Lớp 2, vỏ I/O: service chạy trên Mini Server (transport, link, controller)
│       ├── src/            lib.rs + transport.rs + link.rs + controller.rs + main.rs (demo)
│       └── tests/          Test tích hợp (flow.rs)
│
├── lessons/                HỌC: 12 bài chạy được (examples/l00 ... l11) + README
├── sandbox/                NHÁP: code thử của bạn + 7 bộ bài tập có test + đáp án (bị loại khỏi check.ps1)
├── docs/                   Tài liệu (đánh số theo thứ tự đọc)
├── deploy/                 Cách đưa lên Mini Server: cấu hình mẫu, systemd, hướng dẫn
└── scripts/                Script kiểm tra trước khi commit
```

**Quy tắc đặt chỗ:** logic thuần (không serial, mạng, đồng hồ, file) → `crates/<tên>` riêng, ít dependency.
Thứ chạm vào thế giới ngoài → `edge-service` hoặc crate I/O sau này. Công cụ chỉ để dev/test → có tiền tố
rõ ràng (`montech-sim`). Code học tập **không** để trong `crates/`.

## 2. Một crate gồm những gì

```text
crates/ten-crate/
├── Cargo.toml        [package] dùng version/edition từ workspace; [dependencies] tối thiểu
├── src/
│   ├── lib.rs        cửa trước: doc comment `//!` mô tả crate, khai báo mod, `pub use`
│   ├── modul_a.rs    mỗi file một trách nhiệm
│   └── main.rs       (chỉ nếu là chương trình chạy được)
└── tests/            test tích hợp, mỗi file là một crate test độc lập
```

- Test đơn vị đặt cuối file trong `#[cfg(test)] mod tests`.
- Mỗi crate mở đầu `lib.rs` bằng `//!` nói rõ: làm gì, KHÔNG làm gì, liên quan tài liệu nào.
- Khi một file vượt khoảng 400 dòng hoặc có hai trách nhiệm, tách thành module con.

## 3. Quy ước code

| Hạng mục | Quy ước |
|---|---|
| Đặt tên | hàm, biến, module: `snake_case`; kiểu, trait, enum: `PascalCase`; hằng: `SCREAMING_SNAKE_CASE` |
| Đơn vị | Ghi vào tên: `limit_ml`, `ready_timeout_ms`, `elapsed_ms`. Không dùng số trần khi nghĩa không rõ |
| Hằng số | Không "số ma": `const LOST_AFTER_MISSES: u32 = 3;` kèm comment lý do |
| Lỗi | Hàm có thể thất bại trả `Result`. Kiểu lỗi là `enum` (dùng `thiserror`). **Không `unwrap()` trong code chạy thật**, chỉ trong test, ví dụ, và `expect("lý do")` cho điều bất biến |
| `unsafe` | Cấm trừ khi có lý do, đặt trong module riêng, có test, có comment `// SAFETY:` |
| Comment | Giải thích **vì sao**, không chép lại **cái gì**. Doc `///` cho phần `pub`. Tiếng Việt được |
| Phụ thuộc | Thêm thư viện phải có lý do. Khai báo version ở `[workspace.dependencies]`, crate con dùng `.workspace = true` |
| I/O | Tách `trait` (như `Transport`) để thay bản thật/giả mà không sửa lớp trên |

## 4. Kiểm tra trước khi commit ("definition of done")

Chạy một lệnh:

```powershell
.\scripts\check.ps1
```

Nó chạy lần lượt: `cargo fmt --check`, `cargo clippy ... -D warnings`, `cargo test --workspace`. Cả ba phải
xanh. Antigravity cũng chạy clippy mỗi lần lưu (xem `.vscode/settings.json`).

## 5. Quy trình thêm tính năng

1. Viết **test trước** (hoặc song song) cho hành vi mong muốn, ở crate thuần nếu được.
2. Quyết định chỗ đặt theo mục 1. Cần hành vi phần cứng chưa biết → đối chiếu với dữ liệu thật
   (`docs/02` mục 7, `docs/06`) và ghi giả định trong bộ giả lập.
3. Cài đặt, chạy `scripts/check.ps1`.
4. Cập nhật tài liệu liên quan (`docs/02-...` nếu đổi hiểu biết về giao thức, `docs/04-...` nếu đổi kiến trúc).
5. Commit nhỏ, mỗi commit một ý.

## 6. Cách thêm thứ mới

| Cần thêm | Làm |
|---|---|
| Crate mới | `cargo new crates/ten --lib`, thêm vào `members` của `Cargo.toml` gốc, đổi `Cargo.toml` con sang `version.workspace = true`... |
| Thư viện mới | Thêm vào `[workspace.dependencies]` rồi `ten.workspace = true` ở crate dùng |
| Bài học mới | Tạo `lessons/examples/lNN_ten.rs` có `fn main`, thêm một dòng vào `lessons/README.md` |
| Transport serial thật | Thêm struct implement `Transport` trong `edge-service/src/transport.rs` (hoặc crate `transport-serial` nếu lớn) |
| Cột bơm thứ hai | Một `PumpLink` + `Machine` + `Controller` mới với serial khác, cùng một `Transport` hoặc bus riêng |

## 7. Quản lý phiên bản và git

- Nhánh: `main` luôn xanh (`check.ps1` qua). Làm việc trên nhánh `feat/...`, `fix/...`.
- Commit: ngắn, rõ ý. (Theo thói quen các dự án khác của bạn có thể viết tiếng Việt.)
- Không commit `target/`. Commit `Cargo.lock` (đây là chương trình, không phải thư viện).
- Gắn tag khi triển khai: `v0.1.0`; ghi thay đổi quan trọng vào `CHANGELOG.md` (tạo khi cần).

## 8. Triển khai lên Mini Server

Xem `deploy/README.md`. Tóm tắt:

| Thứ | Linux (khuyến nghị) | Windows |
|---|---|---|
| File chạy | `/opt/fuel-station/bin/edge-service` | `C:\FuelStation\bin\edge-service.exe` |
| Cấu hình | `/etc/fuel-station/config.toml` | `C:\FuelStation\config\config.toml` |
| Dữ liệu (SQLite) | `/var/lib/fuel-station/` | `C:\FuelStation\data\` |
| Log | journald (`journalctl -u fuel-edge`) hoặc `/var/log/fuel-station/` | `C:\FuelStation\logs\` |
| Chạy nền, tự khởi động lại | systemd (`deploy/fuel-edge.service`) | Windows Service |

Build bản phát hành: `cargo build --release -p edge-service`, file ra ở `target/release/`.
Nguyên tắc triển khai: **cấu hình tách khỏi file chạy**, **dữ liệu tách khỏi file chạy** (cập nhật phần
mềm không được xoá dữ liệu), **một lệnh để quay lại bản cũ** (giữ bản trước).
