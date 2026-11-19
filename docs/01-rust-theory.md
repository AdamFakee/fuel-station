# Lý thuyết Rust: cú pháp và các khái niệm chính

Tài liệu tra cứu để đọc song song với `lessons/`. Mỗi mục ghi bài học tương ứng. Có chỗ so sánh với
TypeScript và C++ vì bạn đã quen hai ngôn ngữ đó.

> Cách học: đọc một mục, mở bài học tương ứng, chạy, sửa thử, cố tình gây lỗi và đọc thông báo của
> trình biên dịch. Thông báo lỗi của Rust rất chi tiết và thường gợi ý cách sửa.

---

## 1. Công cụ

| Lệnh | Việc làm |
|---|---|
| `cargo new tên` | Tạo dự án mới |
| `cargo check` | Kiểm tra lỗi nhanh, không tạo file chạy |
| `cargo build` / `cargo build --release` | Biên dịch (debug / tối ưu) |
| `cargo run -p tên-crate` | Chạy một crate trong workspace |
| `cargo run -p lessons --example l00_hello` | Chạy một bài học |
| `cargo test` | Chạy test |
| `cargo fmt` | Định dạng code |
| `cargo clippy` | Linter, gợi ý viết code "Rust hơn" |
| `cargo add tên-crate` | Thêm thư viện vào `Cargo.toml` |
| `cargo doc --open` | Sinh và mở tài liệu từ code |

- **crate** = một đơn vị biên dịch (thư viện `lib.rs` hoặc chương trình `main.rs`).
- **workspace** = nhiều crate chung một `Cargo.toml` gốc và một thư mục `target/`.
- `Cargo.lock` ghi phiên bản chính xác của thư viện; với chương trình chạy thật thì commit file này.
- Tài liệu chuẩn: <https://doc.rust-lang.org/book/> (The Rust Book), <https://doc.rust-lang.org/std/> (thư viện chuẩn).

## 2. Biến và kiểu (bài 0, 1)

```rust
let x = 5;            // bất biến
let mut y = 5;        // có thể đổi
const MAX: u32 = 100; // hằng số, bắt buộc ghi kiểu
let x = x + 1;        // shadowing: khai báo lại cùng tên
```

| Nhóm | Kiểu |
|---|---|
| Số nguyên có dấu | `i8 i16 i32 i64 i128 isize` |
| Số nguyên không dấu | `u8 u16 u32 u64 u128 usize` (`usize` dùng làm chỉ số) |
| Số thực | `f32 f64` |
| Khác | `bool`, `char` (một ký tự Unicode, 4 byte), `()` (kiểu rỗng, "unit") |
| Chuỗi | `&str` (mượn, cố định) và `String` (sở hữu, co giãn) |
| Nhóm | tuple `(i32, String)`, mảng `[u8; 4]`, slice `&[u8]`, `Vec<T>` |

- Không tự đổi kiểu ngầm: viết `x as f64` hoặc `f64::from(x)`.
- Tràn số: dùng `wrapping_*`, `saturating_*`, `checked_*` để chọn hành vi rõ ràng.
- Chuỗi là UTF-8: `"cột".len()` đếm byte (5), `.chars().count()` đếm ký tự (3). Không index `s[0]`.

| TypeScript | Rust |
|---|---|
| `const` / `let` | `let` / `let mut` |
| `number` | `i32`, `u32`, `f64`... (phải chọn) |
| `string` | `String` hoặc `&str` |
| `T[]` | `Vec<T>`, `[T; N]`, `&[T]` |
| `null \| undefined` | `Option<T>` |
| `throw` / `try-catch` | `Result<T, E>` và `?` |

## 3. Hàm và điều khiển luồng (bài 2)

```rust
fn cong(a: i32, b: i32) -> i32 { a + b }   // không có `;` ở dòng cuối = giá trị trả về

let t = if ml > 0 { "bơm" } else { "chờ" }; // if là biểu thức
for i in 0..3 {}      // 0,1,2
for i in 0..=3 {}     // 0,1,2,3
while cond {}
let v = loop { break 42; };                 // loop trả giá trị qua break
match n { 0 => "không", 1..=9 => "một chữ số", _ => "nhiều" }
```

Quy tắc: **câu lệnh kết thúc bằng `;` không có giá trị, biểu thức thì có.** Hầu hết cấu trúc trong Rust
(`if`, `match`, khối `{}`) là biểu thức.

## 4. struct, enum, match (bài 3)

```rust
struct Pump { serial: u32, name: String }          // struct có tên trường
struct Milliliters(u32);                           // tuple struct / newtype
impl Pump {
    fn new(serial: u32, name: &str) -> Self { Self { serial, name: name.into() } }
    fn rename(&mut self, n: &str) { self.name = n.into(); }   // &mut self: sửa
    fn serial(&self) -> u32 { self.serial }                   // &self: đọc
    fn into_name(self) -> String { self.name }                // self: lấy sở hữu
}

enum Command { Lock, Unlock { limit_ml: u32 }, Rename(String) }   // mỗi lựa chọn mang dữ liệu riêng
match cmd {
    Command::Lock => {}
    Command::Unlock { limit_ml } if limit_ml > 50_000 => {}   // guard
    Command::Unlock { limit_ml } => {}
    Command::Rename(name) => {}
}
```

- `match` **phải đầy đủ**: thiếu nhánh là lỗi biên dịch. Đây là nền của FSM an toàn (bài 10).
- `if let Some(x) = opt { ... }` khi chỉ quan tâm một trường hợp; `matches!(v, Pattern)` trả `bool`.
- `#[derive(Debug, Clone, PartialEq, Default)]` tự sinh các trait phổ biến.

## 5. Option và Result (bài 4)

```rust
enum Option<T> { Some(T), None }
enum Result<T, E> { Ok(T), Err(E) }
```

| Cần làm | Dùng |
|---|---|
| Lấy giá trị, có giá trị dự phòng | `.unwrap_or(0)`, `.unwrap_or_default()` |
| Biến đổi giá trị bên trong | `.map(\|x\| ...)` |
| Đổi `Option` thành `Result` | `.ok_or(lỗi)` |
| Đổi `Result` thành `Option` | `.ok()` |
| Truyền lỗi lên cho nơi gọi | `?` |
| Lấy luôn, sập nếu lỗi (chỉ dùng trong test, ví dụ) | `.unwrap()`, `.expect("lý do")` |

`?` trong hàm trả `Result`: nếu `Err` thì **thoát hàm ngay** với lỗi đó (tự đổi kiểu lỗi qua `From`), nếu
`Ok` thì lấy giá trị ra. Quy ước: hàm có thể thất bại thì trả `Result`, **không panic** trong code thật.

Kiểu lỗi: tự viết `enum` (hoặc dùng thư viện `thiserror`, đã dùng trong `montech-codec`).

## 6. Ownership, mượn, lifetime (bài 6)

Ba luật:

1. Mỗi giá trị có đúng **một** chủ sở hữu.
2. Chủ ra khỏi phạm vi thì giá trị bị giải phóng (`drop`). Không có GC, không cần `free`.
3. **Mượn**: nhiều `&T` (chỉ đọc) **hoặc** đúng một `&mut T` (được sửa), không cùng lúc.

```rust
let a = String::from("x");
let b = a;            // MOVE: a không dùng được nữa
let c = b.clone();    // sao chép sâu, tốn chi phí
let n = len(&c);      // mượn đọc
push(&mut c);         // mượn sửa (c phải khai báo mut)
```

- Kiểu `Copy` (số, bool, char, tuple của Copy) được **sao chép** khi gán, không move.
- Tham số hàm: ưu tiên `&str` thay `&String`, `&[T]` thay `&Vec<T>`.
- **Lifetime** `'a` chỉ là chú thích cho compiler biết tham chiếu trả về "mượn" từ tham số nào:
  `fn longest<'a>(a: &'a str, b: &'a str) -> &'a str`. Phần lớn trường hợp compiler tự suy ra.
- Struct giữ dữ liệu lâu dài (nhất là gửi sang luồng khác) thì dùng `String`, `Vec`, không dùng `&str`.

So với C++: Rust kiểm tra bằng compiler những lỗi mà C++ chỉ phát hiện khi chạy (dangling pointer,
use-after-free, data race). Cái giá là phải viết rõ ai sở hữu, ai mượn.

## 7. Collection và iterator (bài 5)

```rust
let mut v = vec![1, 2, 3];  v.push(4);  v.get(10);         // get trả Option, không panic
let mut m: HashMap<&str, u32> = HashMap::new();
*m.entry("51A").or_insert(0) += 5;                         // cộng dồn theo khoá

let tong: u32 = v.iter().sum();
let chan: Vec<_> = v.iter().filter(|&&x| x % 2 == 0).collect();
let b: Vec<_> = v.iter().map(|x| x * x).collect();
```

- `iter()` mượn từng phần tử (`&T`), `iter_mut()` mượn để sửa, `into_iter()` lấy sở hữu.
- Iterator là **lười**: chuỗi `map`/`filter` chỉ chạy khi có `collect`, `sum`, `for`...
- **Closure** `|x| x + 1`: hàm vô danh, bắt biến xung quanh. Ba loại `Fn` (chỉ đọc), `FnMut` (sửa),
  `FnOnce` (tiêu thụ). `move |..|` ép closure sở hữu biến đã bắt.
- `HashMap` không có thứ tự; cần ổn định thì dùng `BTreeMap` hoặc sắp xếp trước khi in.

## 8. Trait và generic (bài 7)

```rust
trait Transport {
    fn exchange(&mut self, req: &[u8]) -> Result<Vec<u8>, String>;
    fn name(&self) -> String { "unknown".into() }   // thân mặc định
}
impl Transport for Loopback { /* ... */ }

fn ping<T: Transport>(t: &mut T) {}        // generic: sinh mã riêng cho từng kiểu (nhanh)
fn ping_dyn(t: &mut dyn Transport) {}      // trait object: chọn lúc chạy (linh hoạt)
let list: Vec<Box<dyn Transport>> = vec![/* các kiểu khác nhau */];
```

Trait chuẩn hay gặp: `Debug`, `Clone`, `Copy`, `PartialEq`, `Eq`, `PartialOrd`, `Default`, `Display`,
`From`/`Into`, `Iterator`, `Drop`, `Send`, `Sync`.

- `trait` ≈ `interface` của TypeScript và lớp trừu tượng thuần ảo của C++, nhưng có thể implement cho
  cả kiểu có sẵn.
- `async fn` trong trait đã được hỗ trợ ổn định (dự án dùng ở `Transport`).

## 9. Smart pointer

| Kiểu | Dùng khi |
|---|---|
| `Box<T>` | Đặt dữ liệu lên heap, hoặc `Box<dyn Trait>` |
| `Rc<T>` | Nhiều chủ sở hữu, **một luồng** |
| `Arc<T>` | Nhiều chủ sở hữu, **nhiều luồng** (đếm tham chiếu nguyên tử) |
| `RefCell<T>` | Sửa dữ liệu qua tham chiếu chỉ đọc, kiểm tra luật mượn lúc chạy (một luồng) |
| `Mutex<T>` / `RwLock<T>` | Sửa dữ liệu chia sẻ giữa các luồng, có khoá |

`Arc<Mutex<T>>` là cặp thường gặp nhất để nhiều luồng/task cùng sửa một dữ liệu.

## 10. Module, crate và quyền truy cập

```rust
mod transport;             // nạp file transport.rs (hoặc transport/mod.rs)
pub mod link;              // công khai ra ngoài crate
use crate::link::PumpLink; // đường dẫn từ gốc crate
pub use controller::Controller; // re-export để bên ngoài gọi gọn
```

- Mặc định mọi thứ **private**; thêm `pub` để công khai. `pub(crate)` chỉ trong crate.
- `lib.rs` là cửa trước của thư viện; chỉ `pub use` những gì muốn bên ngoài dùng.
- Crate trong cùng workspace khai báo dependency kiểu `montech-codec.workspace = true`.

## 11. Đa luồng (bài 8)

| Nhu cầu | Công cụ |
|---|---|
| Chuyển dữ liệu một chiều | `mpsc::channel` (ưu tiên số 1) |
| Nhiều luồng sửa chung | `Arc<Mutex<T>>` |
| Chủ yếu đọc | `Arc<RwLock<T>>` |
| Cờ, bộ đếm đơn giản | `AtomicBool`, `AtomicU32` |
| Mượn biến cục bộ vào luồng | `thread::scope` |

- `thread::spawn(move || ...)`: luồng phải **sở hữu** dữ liệu nó dùng (`'static`).
- `Send` = kiểu được chuyển sang luồng khác; `Sync` = được chia sẻ tham chiếu giữa các luồng.
  Compiler tự suy ra và chặn data race ngay lúc biên dịch.
- Giữ khoá càng ngắn càng tốt; không làm I/O khi đang giữ khoá; khoá nhiều Mutex thì cùng một thứ tự.

## 12. async / await và Tokio (bài 9)

- `async fn` trả về **future** (việc sẽ xong sau). Future chỉ chạy khi được `.await` hoặc `spawn`.
- Runtime (Tokio) chạy hàng nghìn task trên vài luồng. Dùng cho việc **chờ I/O**; việc tính toán nặng
  hoặc hàm chặn thì dùng luồng / `spawn_blocking`.

| Cần | Dùng |
|---|---|
| Chạy nền | `tokio::spawn(async move { ... })` |
| Chờ nhiều việc cùng lúc | `tokio::join!(a, b)` |
| Việc nào xong trước chạy nhánh đó | `tokio::select! { ... }` |
| Hạn chót | `tokio::time::timeout(dur, fut)` |
| Gửi tin giữa task | `mpsc`, `oneshot`, `watch` |
| Hỏi định kỳ | `tokio::time::interval` |
| Gọi hàm chặn | `tokio::task::spawn_blocking` |

Cạm bẫy: không gọi `std::thread::sleep` hay I/O đồng bộ lâu trong async (chặn cả luồng của runtime);
`select!` **huỷ** các nhánh thua, nên chỉ dùng với future "an toàn khi bị huỷ" (như `recv`, `tick`);
không giữ `MutexGuard` của `std::sync::Mutex` qua `.await`.

## 13. State machine (bài 10)

Trạng thái là `enum` (mỗi trạng thái mang dữ liệu riêng), sự kiện là `enum`, và một hàm thuần
`(trạng thái, sự kiện) -> (trạng thái mới, danh sách hành động)`. Tách "quyết định" (thuần, dễ test) khỏi
"thực hiện" (I/O). Xem `crates/pump-fsm` và `docs/04-architecture.md`.

## 14. Test

```rust
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crc_matches_doc() { assert_eq!(xor_crc(&[0x03, 0x99, 0x31]), 0xAB); }
}
```

- Test đơn vị nằm cùng file trong `mod tests`; test tích hợp nằm trong `tests/*.rs` của crate.
- `assert!`, `assert_eq!`, `assert_ne!`, `#[should_panic]`.
- Test async: `#[tokio::test]`; `#[tokio::test(start_paused = true)]` "tua nhanh" thời gian (cần
  feature `test-util`), xem `crates/edge-service/tests/flow.rs`.
- Chạy: `cargo test`, `cargo test -p pump-fsm`, `cargo test tên_hàm`.

## 15. Macro và attribute thường gặp

`println!`, `format!`, `vec!`, `assert!`, `matches!`, `write!`. Macro có dấu `!`. Attribute dạng
`#[...]`: `#[derive(...)]`, `#[cfg(test)]`, `#[allow(...)]`, `#[tokio::main]`, `#[test]`.

## 16. unsafe và FFI (biết để dùng sau)

`unsafe` là chỗ bạn tự cam đoan với compiler. Cần khi gọi thư viện C (SDK của thiết bị chấm công, driver)
qua FFI. Quy tắc: bọc `unsafe` trong một module nhỏ, ngoài giao diện an toàn, và viết test cho nó.

## 17. Mẫu thiết kế thường dùng

- **Newtype**: `struct Milliliters(u32)` để không nhầm đơn vị.
- **`From`/`Into`**: đổi kiểu rõ ràng; `?` dùng `From` để đổi kiểu lỗi.
- **`Default`**: giá trị mặc định + `..Default::default()`.
- **Builder**: dựng struct nhiều tuỳ chọn từng bước.
- **Typestate**: dùng kiểu khác nhau cho từng trạng thái để compiler cấm thao tác sai.
- **Functional core, imperative shell**: lõi logic thuần (dễ test), vỏ ngoài làm I/O. Đây là cách
  `pump-fsm` và `edge-service` chia việc.

## 18. Lỗi biên dịch thường gặp

| Thông báo | Nghĩa là | Cách xử lý |
|---|---|---|
| `borrow of moved value` | Dùng biến sau khi đã chuyển sở hữu | Truyền `&`, hoặc `.clone()` nếu cần hai bản |
| `cannot borrow as mutable more than once` | Hai `&mut` cùng lúc | Thu hẹp phạm vi, tách dữ liệu, hoặc dùng channel |
| `cannot borrow as mutable because also borrowed as immutable` | Đang giữ `&` mà đòi `&mut` | Dùng xong `&` trước khi sửa |
| `does not live long enough` | Tham chiếu sống lâu hơn dữ liệu | Trả về giá trị sở hữu hoặc đổi chỗ khai báo |
| `lifetime may not live long enough` | Thiếu chú thích lifetime | Thêm `'a` như gợi ý của compiler |
| `non-exhaustive patterns` | `match` thiếu nhánh | Thêm nhánh hoặc `_ =>` |
| `future cannot be sent between threads safely` | Giữ thứ không `Send` (vd `MutexGuard`) qua `.await` | Thả khoá trước `.await` |
| `type annotations needed` | Compiler không suy ra kiểu | Ghi kiểu: `let v: Vec<u32> = ...` hoặc `collect::<Vec<_>>()` |
| `the trait bound ... is not satisfied` | Kiểu chưa implement trait cần | Thêm `#[derive(...)]` hoặc `impl` |

Cách đọc lỗi: lấy dòng `error[E....]` đầu tiên, đọc phần `help:` bên dưới, sửa **một lỗi rồi biên dịch
lại** (nhiều lỗi sau thường chỉ là hệ quả của lỗi đầu).
