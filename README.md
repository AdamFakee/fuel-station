# Fuel Station: hệ thống quản lý cấp phát nhiên liệu tại trạm

Service Rust chạy trên **Mini Server** (không màn hình) ở trạm xăng: nhận định danh xe + tài xế, đối chiếu với dữ liệu cục bộ,
mở khoá đúng một lượt đổ trên cột bơm (bộ số Montech qua RS-485), theo dõi lượng đã bơm, ghi nhận giao dịch rồi khoá lại.
Chạy được khi mất Internet; có mạng thì đồng bộ danh mục từ cloud về và đẩy giao dịch lên.

> Repo này vừa là **dự án**, vừa là **nơi học Rust**. Phần học ở `lessons/` và `sandbox/`, không bị luật của dự án.

**Trạng thái:** đã dựng **khung** (cấu trúc, ranh giới, lint, chỗ test). Phần nền tảng (`station-core`: lỗi, `Result`, đơn vị,
định danh) đã có code và test làm mẫu. Phần còn lại là khung rỗng kèm danh sách test cần viết, để bạn tự triển khai.

## Bắt đầu nhanh

```powershell
.\scripts\check.ps1                       # ranh giới crate + fmt + clippy + test (làm trước mỗi lần commit)
cargo test -p station-core                # 12 test mẫu đang chạy
cargo test -p pump-fsm -- --ignored --list  # xem các test còn phải viết của một crate
cargo run -p lessons --example l00_hello  # học Rust
```

Cần Rust stable (`rustup update stable`); `rust-toolchain.toml` đã ghim.

## Bản đồ thư mục

| Thư mục | Nội dung |
|---|---|
| [`crates/`](crates/README.md) | **Mã dự án**, 5 tầng: `domain` (lõi thuần), `ports` (trait), `adapters` (thiết bị thật), `testing` (bản giả), `app` (nối mọi thứ). Mỗi thư mục có README: Input, Output, Không làm |
| [`docs/`](docs) | Tài liệu. Bắt đầu ở `docs/architecture.html` (hoạt ảnh các luồng) |
| [`scripts/`](scripts) | `check.ps1`, `check-deps.ps1` (ranh giới crate), `deps-rules.json` |
| [`lessons/`](lessons/README.md) | 12 bài học Rust chạy được |
| [`sandbox/`](sandbox/README.md) | Chỗ nháp và bài tập |
| [`deploy/`](deploy/README.md) | Đưa lên mini server (chưa làm) |

## Đọc theo thứ tự nào

1. [`crates/README.md`](crates/README.md): các tầng và ai được phụ thuộc ai
2. [`docs/architecture.html`](docs/architecture.html): mở bằng trình duyệt, xem các module giao tiếp thế nào (8 luồng, có hoạt ảnh)
3. [`docs/05-project-structure.md`](docs/05-project-structure.md): cây thư mục, quy trình làm việc, **câu hỏi thiết kế đang mở**
4. [`docs/08-conventions.md`](docs/08-conventions.md): quy ước code và lint
5. [`docs/09-testing.md`](docs/09-testing.md): quy tắc unit test
6. [`docs/07-local-data.md`](docs/07-local-data.md): dữ liệu cục bộ, outbox, auth log, đồng bộ
7. [`docs/02-montech-protocol.md`](docs/02-montech-protocol.md) và [`docs/isapi/`](docs/isapi): giao thức bộ số và tài liệu ISAPI của máy chấm công
8. Học Rust: [`docs/00-learning-path.md`](docs/00-learning-path.md), [`docs/01-rust-theory.md`](docs/01-rust-theory.md), [`lessons/README.md`](lessons/README.md)

## Cảnh báo quan trọng

- Dữ liệu thật cho thấy trụ **vẫn cho bơm sau khi một lần kết thúc** (lít cài đặt về 50 000 000 ml), nên luôn khoá sau mỗi lần bơm
  (xem [`docs/02`](docs/02-montech-protocol.md) mục 7.3).
- Thiết bị đặt trong cột bơm là vùng dễ cháy nổ và phép đo là **phương tiện đo lường**: cần chứng nhận chống cháy nổ và kiểm định theo
  quy định. Phần mềm này không thay thế các yêu cầu đó.
