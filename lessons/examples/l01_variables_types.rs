//! BÀI 1 — Biến và kiểu dữ liệu
//!
//! Chạy:  cargo run -p lessons --example l01_variables_types

/// Hằng số: viết HOA, bắt buộc ghi kiểu, dùng cho giá trị cố định (tránh "số ma").
const MAX_LIMIT_ML: u32 = 100_000; // dấu _ chỉ để dễ đọc

fn main() {
    // 1. `let` là biến BẤT BIẾN. Muốn đổi phải có `mut`.
    let so_lit = 20;
    // so_lit = 25; // LỖI biên dịch: không gán lại biến bất biến. Thử bỏ comment xem lỗi.
    let mut tong_ml = 0;
    tong_ml += 1500;
    println!("{so_lit} lít, tổng {tong_ml} ml, tối đa {MAX_LIMIT_ML} ml");

    // 2. Shadowing: khai báo lại cùng tên (được phép đổi cả kiểu).
    let nhap = "  42  ";
    let nhap = nhap.trim(); // vẫn là chuỗi nhưng đã cắt khoảng trắng
    let nhap: u32 = nhap.parse().unwrap(); // giờ là số
    println!("nhap = {nhap}");

    // 3. Số nguyên: i8 i16 i32 i64 (có dấu), u8 u16 u32 u64 (không dấu).
    //    usize = kiểu dùng làm chỉ số mảng.
    let byte: u8 = 255; // 1 byte, 0..=255
    let serial: u32 = 1234;
    let am: i32 = -5;
    let chi_so: usize = 2;
    println!("{byte} {serial} {am} {chi_so}");
    println!("u8 tối đa = {}, u32 tối đa = {}", u8::MAX, u32::MAX);

    // 4. Tràn số: phải chọn rõ cách xử lý (ở bản debug, cộng tràn sẽ panic).
    let a: u8 = 250;
    println!("wrapping   : {}", a.wrapping_add(10)); // 4   (quay vòng)
    println!("saturating : {}", a.saturating_add(10)); // 255 (dừng ở mức tối đa)
    println!("checked    : {:?}", a.checked_add(10)); // None (báo lỗi bằng Option)
    println!("checked ok : {:?}", a.checked_add(5)); // Some(255)

    // 5. Ép kiểu phải viết rõ bằng `as` (Rust không tự đổi ngầm).
    let ml: u32 = 2500;
    let lit = ml as f64 / 1000.0;
    println!("{ml} ml = {lit} lít");
    let lon: u32 = 300;
    println!("300 as u8 = {} (bị cắt bớt, cẩn thận!)", lon as u8);

    // 6. Số thực, bool, ký tự.
    let don_gia: f64 = 20_000.5;
    let dang_bom: bool = true;
    let ky_tu: char = 'ộ'; // char là 1 ký tự Unicode (4 byte)
    println!("{don_gia} {dang_bom} {ky_tu}");

    // 7. Tuple (nhóm giá trị khác kiểu) và mảng (cùng kiểu, độ dài cố định).
    let cot = ("Cột 1", 1234u32);
    println!("{} có serial {}", cot.0, cot.1);
    let (ten, ma) = cot; // tách tuple
    println!("{ten} / {ma}");

    let mut diem = [10, 20, 30];
    diem[0] = 15;
    println!("{:?} dài {}", diem, diem.len());
    let khung = [0u8; 4]; // 4 phần tử đều bằng 0
    println!("{khung:?}");

    // 8. Chuỗi: `&str` (mượn, cố định) và `String` (sở hữu, thay đổi được).
    let a: &str = "xin chào";
    let mut s = String::from("cột ");
    s.push_str("số 1"); // nối một chuỗi
    s.push('!'); // nối đúng một ký tự
    println!("{a} / {s}");
    // Chuỗi là UTF-8: `len()` đếm BYTE, không phải ký tự.
    println!("'{s}' dài {} byte, {} ký tự", s.len(), s.chars().count());

    // BÀI TẬP:
    // 1. Tính số tiền = số lít * đơn giá (kiểu u64) từ 2500 ml và 20000 đ/lít.
    // 2. Thử `let x: u8 = 256;` xem trình biên dịch nói gì.
}
