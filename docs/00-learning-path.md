# Lộ trình học và làm (Rust cho dự án trạm xăng)

Thời gian ghi bên dưới chỉ là **ước lượng** cho người đã biết lập trình (bạn biết TypeScript, C++ và
đã học đa luồng). Học theo thứ tự, mỗi giai đoạn có **tiêu chí hoàn thành**; chưa đạt thì chưa sang giai
đoạn sau.

```text
GĐ0  Cài đặt            ✅ xong (Rust stable + Antigravity)
GĐ1  Cú pháp nền        lessons l00 - l05
GĐ2  Tư duy Rust        lessons l06 - l07
GĐ3  Đồng thời          lessons l08 - l09
GĐ4  FSM + byte         lessons l10 - l11, đọc crates/montech-codec, pump-fsm
GĐ5  Dự án thật         đọc montech-sim, edge-service, rồi tự mở rộng
GĐ6  Ghép phần cứng     cổng serial thật, SQLite, hàng đợi cloud, API
GĐ7  Vận hành           service chạy nền, log, triển khai Mini Server
GĐ8  Giao diện          React + (Tauri hoặc web) cho đăng ký khuôn mặt
```

## GĐ0. Cài đặt (đã xong)

- Rust stable, `cargo`, `clippy`, `rustfmt`, `rust-src`.
- Antigravity IDE với `rust-analyzer`, Even Better TOML, CodeLLDB, Dependi, Tauri.
- Kiểm tra: `cargo test --workspace` trong thư mục này phải xanh.

## GĐ1. Cú pháp nền (khoảng 3-4 buổi)

| Bài | Nội dung |
|---|---|
| l00 | `println!`, định dạng |
| l01 | biến, kiểu, tràn số, chuỗi |
| l02 | hàm, `if`, vòng lặp, `match` số |
| l03 | `struct`, `enum`, `impl`, `match` |
| l04 | `Option`, `Result`, `?`, kiểu lỗi |
| l05 | `Vec`, `HashMap`, iterator, closure |

Đọc kèm: `docs/01-rust-theory.md` mục 1-7. Sách chính: *The Rust Book* chương 1-9.
Luyện tay: `sandbox/` bài `ex01` đến `ex05` (`cargo test -p sandbox ex01`).
**Tiêu chí:** làm hết "BÀI TẬP" cuối mỗi file mà không chép; tự viết được hàm đọc chuỗi `"20.5"` ra số
ml, trả `Result` với kiểu lỗi riêng.

## GĐ2. Tư duy Rust (khoảng 3-4 buổi, phần khó nhất)

| Bài | Nội dung |
|---|---|
| l06 | ownership, mượn, lifetime |
| l07 | trait, generic, trait object |

Đọc kèm: lý thuyết mục 6, 8, 9; Rust Book chương 4, 10, 15.
**Tiêu chí:** giải thích được vì sao `let b = a;` làm `a` mất hiệu lực, khi nào dùng `&`, `&mut`,
`clone`; tự viết trait `Describe` và implement cho hai kiểu; đọc hiểu được lỗi "borrow of moved value".

## GĐ3. Đồng thời (khoảng 3 buổi)

| Bài | Nội dung |
|---|---|
| l08 | thread, channel, `Arc<Mutex>`, atomic, scope |
| l09 | async, Tokio, `select!`, `timeout`, `watch` |

Đọc kèm: lý thuyết mục 11, 12; Rust Book chương 16-17; **Tokio tutorial** <https://tokio.rs/tokio/tutorial>.
**Tiêu chí:** viết được chương trình hai task giao tiếp bằng `mpsc`, có `timeout`, có dừng êm bằng
`oneshot` hoặc đóng kênh; biết khi nào dùng thread, khi nào dùng async.

## GĐ4. FSM và byte (khoảng 3-4 buổi)

| Bài / Crate | Nội dung |
|---|---|
| l10 | state machine từng bước |
| l11 | little-endian, XOR CRC, dựng và giải mã khung |
| `crates/montech-codec` | codec thật + test từ ví dụ trong tài liệu hãng |
| `crates/pump-fsm` | FSM đầy đủ cho một cột bơm + test |

**Tiêu chí:** đọc hiểu từng nhánh `transition`; tự thêm một sự kiện mới (vd `Pause`) kèm test; chạy
`cargo test -p montech-codec -p pump-fsm` xanh.

## GĐ5. Dự án thật (khoảng 1-2 tuần)

- Đọc `crates/montech-sim` (bộ giả lập bộ số) rồi `crates/edge-service` (transport, link, controller).
- Chạy demo: `cargo run -p edge-service`; chạy test tích hợp: `cargo test -p edge-service`.
- Tự mở rộng (làm từng việc, mỗi việc kèm test):
  1. Hỗ trợ **nhiều cột bơm** (mỗi cột một controller).
  2. Thêm sự kiện `Cancel` từ ngoài vào controller.
  3. Dùng lệnh `0x06` để đọc tổng lít tích luỹ và đối chiếu.
  4. Thêm cấu hình (số serial, chu kỳ hỏi, timeout) đọc từ file TOML (`serde` + `toml`).

## GĐ6. Ghép phần cứng và dữ liệu (chờ có thiết bị và tài liệu)

- Bản `Transport` cổng serial thật (`tokio-serial`): đặt tốc độ, parity, timeout, xử lý half-duplex.
- SQLite (`rusqlite` hoặc `sqlx`): bảng xe, tài xế, hạn mức, giao dịch.
- Hàng đợi gửi lên cloud (outbox pattern), ID chống trùng, thử lại có giãn cách.
- API cục bộ (`axum`): quản lý xe, tài xế, đăng ký khuôn mặt (qua Mini Server).
- Nhận sự kiện từ thiết bị định danh (tuỳ hãng: HTTP push, SDK, Wiegand).
- Hành vi bộ số đã được đối chiếu với dữ liệu thật của hãng: xem `docs/02-montech-protocol.md` mục 7 và `docs/06-montech-test-tool.md`.

## GĐ7. Vận hành

- Chạy như service (systemd hoặc Windows Service), tự khởi động lại, ghi log (`tracing`).
- Kiểm thử mất điện, mất mạng, rút cáp RS-485 giữa lúc đang bơm.
- Xem `deploy/README.md` và `docs/05-project-structure.md`.

## GĐ8. Giao diện

- Web app React đăng ký khuôn mặt vào máy chấm công, gọi API của Mini Server.
- Tauri chỉ cần nếu làm **app desktop** (vd chụp webcam, cài trên máy văn phòng). Mini Server không
  màn hình nên không chạy Tauri. Học Tauri v2 khi tới bước này: <https://tauri.app>.

## Nguồn học

| Nguồn | Dùng để |
|---|---|
| *The Rust Programming Language* (Rust Book) | Nền tảng, đọc tuần tự |
| *Rust by Example* | Tra nhanh bằng ví dụ |
| *Rustlings* (bài tập nhỏ, chạy trong terminal) | Luyện tay cú pháp |
| Tokio tutorial | Async, channel, select |
| `cargo doc --open` và docs.rs | Tra API của thư viện đang dùng |
| *Rust API Guidelines* | Quy ước đặt tên, thiết kế API |

## Thói quen học

1. Mỗi buổi: đọc 1 mục lý thuyết → chạy bài → **cố tình gây lỗi** → sửa → làm bài tập.
2. Luôn chạy `cargo fmt`, `cargo clippy` và đọc gợi ý của clippy: nó dạy cách viết Rust chuẩn.
3. Chưa hiểu thì viết test nhỏ để thử, đừng đoán.
4. Gặp lỗi compiler: đọc `help:` đầu tiên, sửa từng lỗi một.
5. Hành vi phần cứng chưa rõ thì đối chiếu với dữ liệu thật và phần mềm test của hãng (`docs/06-montech-test-tool.md`).
