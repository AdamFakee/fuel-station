# Bài học Rust

Mỗi bài là một file chạy được trong `examples/`, chú thích tiếng Việt từng bước, cuối file có **BÀI TẬP**.

```powershell
cargo run -p lessons --example l00_hello
```

## Danh sách

| Bài | File | Nội dung | Đọc lý thuyết |
|---|---|---|---|
| 0 | [`l00_hello`](examples/l00_hello.rs) | `println!`, định dạng chuỗi và số | `01-rust-theory` §1-2 |
| 1 | [`l01_variables_types`](examples/l01_variables_types.rs) | biến, `mut`, shadowing, kiểu số, tràn số, tuple, mảng, `String` | §2 |
| 2 | [`l02_control_flow_functions`](examples/l02_control_flow_functions.rs) | hàm, `if`, `loop`/`while`/`for`, `match` số | §3 |
| 3 | [`l03_struct_enum_match`](examples/l03_struct_enum_match.rs) | `struct`, `impl`, `enum` mang dữ liệu, `match`, `derive` | §4 |
| 4 | [`l04_option_result`](examples/l04_option_result.rs) | `Option`, `Result`, `?`, kiểu lỗi riêng | §5 |
| 5 | [`l05_collections_iterators`](examples/l05_collections_iterators.rs) | `Vec`, `HashMap`, iterator, closure | §7 |
| 6 | [`l06_ownership_borrowing`](examples/l06_ownership_borrowing.rs) | sở hữu, mượn, lifetime (khó nhất) | §6 |
| 7 | [`l07_traits_generics`](examples/l07_traits_generics.rs) | trait, generic, trait object | §8-9 |
| 8 | [`l08_threads`](examples/l08_threads.rs) | thread, channel, `Arc<Mutex>`, atomic, scope | §11 |
| 9 | [`l09_async_tokio`](examples/l09_async_tokio.rs) | async/await, Tokio, `select!`, `timeout` | §12 |
| 10 | [`l10_fsm`](examples/l10_fsm.rs) | state machine từng bước | §13 |
| 11 | [`l11_bytes_frames`](examples/l11_bytes_frames.rs) | little-endian, XOR CRC, dựng khung RS-485 | `02-montech-protocol` |

**Luyện tay:** sau mỗi nhóm bài, làm bộ bài tập tương ứng trong [`sandbox/`](../sandbox/README.md)
(có test tự chấm, có đáp án tham khảo) và dùng `sandbox/examples/` làm chỗ nháp.

Sau bài 11 hãy tự viết mã dự án thật: bắt đầu từ `crates/domain/station-core` (đã có nền tảng lỗi, đơn vị, định danh làm
mẫu), rồi `crates/domain/montech-codec` và `crates/domain/pump-fsm` (đang là khung rỗng có sẵn danh sách test cần viết).
Đọc `crates/README.md` trước.

## Cách học mỗi bài (20-40 phút)

1. Đọc mục lý thuyết tương ứng.
2. Mở file, đọc chú thích từ trên xuống, **dự đoán kết quả** rồi mới chạy.
3. Chạy và so với dự đoán.
4. **Cố tình gây lỗi**: bỏ comment các dòng ghi "LỖI" để đọc thông báo của compiler.
5. Sửa thử giá trị, thêm `println!` để quan sát.
6. Làm BÀI TẬP cuối file, **tự gõ không chép**. Lưu bài làm ở file riêng, ví dụ
   `examples/l03_bai_tap.rs` (tự tạo; nhớ không commit nếu chỉ để thử).

## Mẹo khi bị kẹt

- Đọc dòng `error[E....]` đầu tiên và phần `help:`. Sửa từng lỗi một rồi biên dịch lại.
- `cargo clippy` hay gợi ý cách viết ngắn gọn và đúng chuẩn hơn.
- Xem thư viện chuẩn: <https://doc.rust-lang.org/std/>. Gõ tên kiểu vào ô tìm kiếm.
- Chưa hiểu một đoạn thì tách ra file nháp `examples/thu.rs` và thử nhỏ.
