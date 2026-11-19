//! BÀI 7 — Trait và generic (cách Rust làm "interface")
//!
//! Chạy:  cargo run -p lessons --example l07_traits_generics
//!
//! Trong dự án: `Transport` là trait. Có bản giả lập (`SimTransport`) và sau này bản cổng
//! serial thật. Code phía trên chỉ biết trait nên đổi qua lại dễ dàng.

use std::fmt;

// ---------------------------------------------------------------------------
// trait = tập hợp hành vi mà một kiểu phải có
// ---------------------------------------------------------------------------

trait Transport {
    fn name(&self) -> String;
    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, String>;

    /// Hàm có sẵn thân: kiểu nào implement cũng dùng được, hoặc ghi đè.
    fn describe(&self) -> String {
        format!("transport '{}'", self.name())
    }
}

/// Trả lại đúng dữ liệu nhận được.
struct Loopback;
/// Không bao giờ trả lời (giả lập thiết bị mất kết nối).
struct Silent;

impl Transport for Loopback {
    fn name(&self) -> String {
        "loopback".into()
    }
    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, String> {
        Ok(request.to_vec())
    }
}

impl Transport for Silent {
    fn name(&self) -> String {
        "silent".into()
    }
    fn exchange(&mut self, _request: &[u8]) -> Result<Vec<u8>, String> {
        Err("hết thời gian chờ".into())
    }
    fn describe(&self) -> String {
        "thiết bị im lặng".into() // ghi đè hàm mặc định
    }
}

// ---------------------------------------------------------------------------
// Generic: hàm hoạt động với MỌI kiểu thoả điều kiện (trait bound)
// ---------------------------------------------------------------------------

/// Static dispatch: compiler tạo một bản hàm riêng cho từng kiểu, nhanh nhất.
fn ping<T: Transport>(t: &mut T) -> bool {
    t.exchange(&[0x01]).is_ok()
}

/// Dynamic dispatch (trait object): quyết định lúc chạy, cho phép để nhiều kiểu trong cùng Vec.
fn ping_dyn(t: &mut dyn Transport) -> bool {
    t.exchange(&[0x01]).is_ok()
}

fn largest<T: PartialOrd + Copy>(items: &[T]) -> T {
    let mut best = items[0];
    for &item in items {
        if item > best {
            best = item;
        }
    }
    best
}

// ---------------------------------------------------------------------------
// Trait chuẩn thường gặp: Display, From, Default
// ---------------------------------------------------------------------------

struct Liters(f64);

impl fmt::Display for Liters {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:.1} L", self.0)
    }
}

impl From<u32> for Liters {
    fn from(ml: u32) -> Self {
        Liters(f64::from(ml) / 1000.0)
    }
}

// 1. NẠP CHỒNG TOÁN TỬ (Operator Overloading bằng trait Add):
// `type Output = Liters` cho compiler biết phép cộng trả về kiểu gì.
impl std::ops::Add for Liters {
    type Output = Liters;
    fn add(self, other: Liters) -> Self::Output {
        Liters(self.0 + other.0)
    }
}

// 2. EXTENSION TRAIT (Giống hệt `extension` trong Dart/Flutter):
// Dạy thêm phương thức mới cho kiểu `u32` có sẵn của ngôn ngữ.
trait KiemTra {
    fn la_so_chan(&self) -> bool;
}

impl KiemTra for u32 {
    fn la_so_chan(&self) -> bool {
        self % 2 == 0
    }
}

/// `impl Trait` ở tham số: "bất kỳ kiểu nào hiển thị được".
fn show(x: impl fmt::Display) {
    println!("show: {x}");
}

fn main() {
    let mut loopback = Loopback;
    let mut silent = Silent;
    println!("{}", loopback.describe());
    println!("{}", silent.describe());
    println!("ping loopback: {}", ping(&mut loopback));
    println!("ping silent  : {}", ping(&mut silent));

    // Nhiều kiểu khác nhau trong một danh sách nhờ `Box<dyn Trait>`.
    let mut all: Vec<Box<dyn Transport>> = vec![Box::new(Loopback), Box::new(Silent)];
    for t in all.iter_mut() {
        println!("{} -> ping {}", t.name(), ping_dyn(t.as_mut()));
    }

    println!(
        "lớn nhất: {} / {} / {}",
        largest(&[1, 5, 3]),
        largest(&[3.5, 2.7]),
        largest(&['a', 'z', 'm']),
    );

    let l: Liters = 2500u32.into(); // `From` cho ta `.into()` miễn phí
    println!("{l}");
    show(l);
    show(42);
    show("chuỗi");

    // Thử nghiệm toán tử '+' (Add trait):
    let tong_lit = Liters(10.0) + Liters(5.5);
    println!("Cộng 2 bình xăng bằng dấu '+': {tong_lit}");

    // Thử nghiệm Extension Trait (như Dart extension):
    println!("Số 10 có chẵn không? {}", 10u32.la_so_chan());
    println!("Số 7 có chẵn không? {}", 7u32.la_so_chan());

    // BÀI TẬP:
    // 1. Thêm struct `Flaky` implement Transport: lần gọi chẵn thì Ok, lần lẻ thì Err (cần một trường đếm).
    // 2. Viết trait `Describe` với hàm `fn describe(&self) -> String` và implement cho `u32` và `&str`.
}
