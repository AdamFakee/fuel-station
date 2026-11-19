# Sandbox: chỗ học và code nháp của bạn

Mọi thứ ở đây là **của bạn**: viết bậy, xoá, làm hỏng đều được. Crate này **bị loại khỏi**
`scripts/check.ps1`, nên code nháp hay bài tập chưa làm xong không làm đỏ kiểm tra của dự án.

```text
sandbox/
├── src/
│   ├── main.rs          Chương trình nháp:  cargo run -p sandbox
│   └── exercises/       7 bộ bài tập CÓ TEST (xem bên dưới)
├── examples/            Mỗi file một thử nghiệm riêng
│   ├── template.rs      Mẫu: copy thành file mới của bạn
│   └── scratch_async.rs Mẫu cho thử nghiệm async / Tokio
└── solutions/           Đáp án tham khảo (đừng xem trước khi tự làm)
```

## 1. Code nháp tự do

| Muốn | Làm |
|---|---|
| Thử nhanh một ý | Sửa `src/main.rs` rồi `cargo run -p sandbox` |
| Giữ một thử nghiệm | Copy `examples/template.rs` → `examples/ten_cua_ban.rs`, chạy `cargo run -p sandbox --example ten_cua_ban` |
| Thử async | Copy `examples/scratch_async.rs` |
| Dùng thư viện mới | `cargo add -p sandbox ten-thu-vien` |
| Dùng code của dự án | `cargo add -p sandbox --path crates/domain/station-core` (đổi đường dẫn theo crate muốn thử). Đã có sẵn `tokio` |

Mẹo: đặt tên thử nghiệm theo bài (`l05_thu_hashmap.rs`) để sau này dễ tìm. Cài `cargo-watch` nếu
muốn tự chạy lại mỗi lần lưu: `cargo install cargo-watch`, rồi `cargo watch -x "run -p sandbox"`.

## 2. Bài tập có test (học kiểu "làm cho test xanh")

Mỗi file trong `src/exercises/` là một bài. Hàm đã có sẵn tên, tham số, kiểu trả về, thân là `todo!()`.
**Việc của bạn là viết thân hàm cho đến khi test xanh.** Phần TEST ở cuối file là đề bài, đừng sửa.

| Bài | Ôn bài học | Làm gì | Chạy |
|---|---|---|---|
| ex01_basics | l01, l02 | `is_even`, `sum_to` (vòng `while`), `amount` (không tràn số), `classify` | `cargo test -p sandbox ex01` |
| ex02_structs | l03 | struct `Pump` với `new`, `add`, `revenue`, `rename` | `... ex02` |
| ex03_errors | l04 | `parse_liters("12.5") -> Result<u32, String>` (ra 12500 ml) | `... ex03` |
| ex04_collections | l05 | đếm số lần đổ theo biển số, lọc biển số đổ nhiều | `... ex04` |
| ex05_ownership | l06 | `count_vowels`, `longest_word` (trả về lát cắt mượn), `append_all` | `... ex05` |
| ex06_fsm | l10 | viết `step` của FSM, có thêm sự kiện `Cancel` | `... ex06` |
| ex07_bytes | l11 | `parse_hex`, `xor_crc`, dựng khung `ReadStatus` đúng với tài liệu hãng | `... ex07` |

```powershell
cargo test -p sandbox ex03        # chạy riêng một bài
cargo test -p sandbox             # chạy tất cả (ban đầu 31 test đều đỏ)
cargo test -p sandbox -- --nocapture   # xem cả println! trong test
```

### Cách làm một bài

1. Đọc bài học tương ứng ở `lessons/`, rồi mở file bài tập, đọc ghi chú đầu file và phần TEST cuối file.
2. Làm **từng hàm một**: thay một `todo!()`, chạy test, đọc kết quả. Đừng viết hết rồi mới chạy.
3. Test đỏ thì đọc dòng `assertion ... left/right`: `left` là kết quả của bạn, `right` là mong đợi.
4. Gợi ý nằm ngay trong `todo!("gợi ý: ...")`. Chưa đủ thì đọc `docs/01-rust-theory.md`.
5. Xong cả bài thì chạy `cargo clippy -p sandbox` xem có gợi ý viết gọn hơn không.
6. Rồi mới so với `solutions/exNN_*.rs.txt`. Cách của bạn khác đáp án mà test vẫn xanh là hoàn toàn ổn.

## 3. Tự đặt thêm đề

Thêm file `src/exercises/ex08_ten.rs`, khai báo `pub mod ex08_ten;` trong `src/exercises/mod.rs`, và **viết
test trước**. Đó là cách luyện tốt nhất: nghĩ "hàm này phải làm gì" trước khi nghĩ "làm thế nào".
Gợi ý đề: đọc khung trả lời lệnh `0x04` từ chuỗi hex thành struct; đếm lượt đổ theo giờ; thêm trạng thái
`Faulted` vào FSM của ex06; viết `Transport` giả luân phiên Ok/Err cho bài l07.

## 4. Khi muốn đưa code vào dự án thật

Code nháp ở đây không tự vào `crates/`. Muốn dùng: đưa vào crate đúng chỗ (xem
`docs/05-project-structure.md`), thêm test, chạy `.\scripts\check.ps1` (clippy chặt hơn sandbox).
