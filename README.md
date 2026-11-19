# Fuel Station: hệ thống quản lý cấp phát nhiên liệu tại trạm

Service Rust chạy trên **Mini Server** (không màn hình) ở trạm xăng: nhận định danh xe + tài xế, kiểm tra,
mở khoá đúng một lượt đổ trên cột bơm (bộ số Montech qua RS-485), theo dõi lượng đã bơm, ghi nhận giao
dịch rồi khoá lại. Chạy được khi mất Internet, có mạng thì đồng bộ lên đám mây.

> Repo này vừa là **dự án**, vừa là **nơi học Rust** theo đúng những gì dự án cần. Bắt đầu ở
> [`docs/00-learning-path.md`](docs/00-learning-path.md).

## Bắt đầu nhanh

```powershell
cargo test --workspace                          # chạy toàn bộ test (phải xanh)
cargo run -p edge-service                       # demo một lượt đổ trên bộ giả lập
cargo run -p lessons --example l00_hello        # chạy bài học đầu tiên
.\scripts\check.ps1                             # fmt + clippy + test trước khi commit
```

Cần Rust stable (`rustup update stable`). `rust-toolchain.toml` đã ghim sẵn.

## Bản đồ thư mục

| Thư mục | Nội dung |
|---|---|
| [`lessons/`](lessons/README.md) | 12 bài học Rust chạy được, từ `println!` đến FSM và byte khung RS-485 |
| [`sandbox/`](sandbox/README.md) | **Chỗ nháp của bạn**: code thử tự do + 7 bộ bài tập có test + đáp án (không bị `check.ps1` kiểm tra) |
| [`crates/montech-codec`](crates/montech-codec/src/lib.rs) | Mã hoá / giải mã khung Montech (logic thuần, có test từ ví dụ trong tài liệu hãng) |
| [`crates/pump-fsm`](crates/pump-fsm/src/lib.rs) | State machine một cột bơm (logic thuần) |
| [`crates/montech-sim`](crates/montech-sim/src/lib.rs) | Bộ số giả lập để phát triển và test khi chưa có cột bơm |
| [`crates/edge-service`](crates/edge-service/src) | Service: transport → link → controller (nối codec + FSM) |
| [`docs/`](docs) | Tài liệu: lộ trình, lý thuyết Rust, giao thức, kiến trúc, phần mềm test của hãng, cấu trúc dự án |
| [`deploy/`](deploy/README.md) | Bố trí thư mục, systemd, cấu hình mẫu, checklist nghiệm thu |
| `scripts/` | `check.ps1` |
| [`tools/console`](tools/console/README.md) | Web console (Python): thêm tài xế/xe/thẻ/ảnh lên máy chấm công, nghe event thật, điều khiển bộ số, ghi giao dịch. Có test với máy chấm công giả |

## Đọc theo thứ tự nào

1. [`docs/00-learning-path.md`](docs/00-learning-path.md): lộ trình và tiêu chí hoàn thành từng giai đoạn
2. [`docs/01-rust-theory.md`](docs/01-rust-theory.md): cú pháp và khái niệm chính (tra cứu song song với bài học)
3. [`lessons/README.md`](lessons/README.md): học từng bài
4. [`docs/04-architecture.md`](docs/04-architecture.md): hệ thống hoạt động thế nào
5. [`docs/02-montech-protocol.md`](docs/02-montech-protocol.md): giao thức (đã đối chiếu 17 khung thật)
6. [`docs/06-montech-test-tool.md`](docs/06-montech-test-tool.md): phần mềm test của hãng làm gì, và `edge-service` còn thiếu gì so với nó
7. [`docs/05-project-structure.md`](docs/05-project-structure.md): quy ước và quy trình làm việc

## Trạng thái

| Hạng mục | Trạng thái |
|---|---|
| Codec Montech + test từ ví dụ hãng | ✅ xong |
| FSM một cột bơm + test | ✅ xong |
| Bộ giả lập bộ số | ✅ xong (hành vi chưa có trong tài liệu là **giả định**) |
| Controller + demo + test tích hợp | ✅ xong |
| Transport cổng serial thật | ⏳ chờ tài liệu và thiết bị |
| SQLite, hàng đợi đồng bộ cloud | ⏳ chưa làm |
| API cục bộ, nhận sự kiện định danh | ⏳ chờ chọn thiết bị định danh |
| Nhiều cột bơm, cấu hình từ file, log | ⏳ chưa làm |
| Chạy như service trên Mini Server | ⏳ khung có trong `deploy/` |

## Cảnh báo quan trọng

- Hành vi bộ số khi **mất điện** và **mất liên lạc** chưa có trong tài liệu hãng; hiện là giả định trong
  `montech-sim`. Dữ liệu thật cho thấy trụ **vẫn cho bơm sau khi một lần kết thúc** (lít cài đặt về
  50 000 000 ml), nên luôn khoá sau mỗi lần bơm (xem [`docs/02`](docs/02-montech-protocol.md) mục 7.3 và
  [`docs/04`](docs/04-architecture.md) mục 6).
- Thiết bị đặt trong cột bơm là vùng dễ cháy nổ và phép đo là **phương tiện đo lường**: cần chứng nhận
  chống cháy nổ và kiểm định theo quy định. Phần mềm này không thay thế các yêu cầu đó.
