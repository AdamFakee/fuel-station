//! BÀI 6 — Ownership (sở hữu), borrowing (mượn) và lifetime
//!
//! Đây là khái niệm KHÁC BIỆT nhất của Rust so với TypeScript và C++. Đọc chậm bài này.
//!
//! Chạy:  cargo run -p lessons --example l06_ownership_borrowing
//!
//! Ba luật:
//!   1. Mỗi giá trị có đúng MỘT chủ sở hữu.
//!   2. Chủ ra khỏi phạm vi thì giá trị bị giải phóng (drop): không cần free, không có GC.
//!   3. Có thể MƯỢN: nhiều `&` (chỉ đọc) HOẶC đúng một `&mut` (được sửa), không cùng lúc.

/// Nhận quyền sở hữu: `s` bị drop khi hàm kết thúc.
fn takes_ownership(s: String) -> usize {
    s.len()
}

/// Mượn để đọc (khuyên dùng `&str` thay cho `&String`).
fn borrows(s: &str) -> usize {
    s.len()
}

/// Mượn để sửa.
fn append_exclamation(s: &mut String) {
    s.push('!');
}

/// Lifetime `'a`: "giá trị trả về sống không lâu hơn hai tham số". Compiler cần biết điều này
/// khi hàm trả về một tham chiếu.
fn longest<'a>(a: &'a str, b: &'a str) -> &'a str {
    if a.len() >= b.len() { a } else { b }
}

/// Trả về lát cắt mượn từ chuỗi gốc.
fn first_word(s: &str) -> &str {
    s.split_whitespace().next().unwrap_or("")
}

fn main() {
    // 1. MOVE: gán hoặc truyền vào hàm sẽ chuyển quyền sở hữu.
    let a = String::from("xin chào");
    let b = a; // `a` đã bị chuyển sang `b`
    // println!("{a}"); // LỖI: borrow of moved value `a`. Thử bỏ comment.
    println!("b = {b}");

    // 2. Kiểu nhỏ trên stack (số, bool, char) có trait Copy nên được SAO CHÉP, không move.
    let x = 5;
    let y = x;
    println!("x = {x}, y = {y}");

    // 3. Muốn có hai bản độc lập thì `clone()` (tốn chi phí, dùng có chủ đích).
    let c = b.clone();
    println!("b = {b}, c = {c}");

    // 4. MƯỢN bằng `&`: hàm chỉ đọc, ta vẫn giữ quyền sở hữu.
    let len = borrows(&c);
    println!("'{c}' dài {len} byte");

    // 5. Truyền quyền sở hữu vào hàm: sau đó không dùng được nữa.
    let n = takes_ownership(c);
    println!("takes_ownership trả về {n}");
    // println!("{c}"); // LỖI: c đã bị chuyển vào hàm.

    // 6. MƯỢN ĐỂ SỬA: cần `mut` ở biến và `&mut` khi truyền.
    let mut s = String::from("cột 1");
    append_exclamation(&mut s);
    println!("{s}");

    // 7. Luật mượn: nhiều `&` cùng lúc thì được...
    let r1 = &s;
    let r2 = &s;
    println!("{r1} {r2}");
    // ...rồi mới `&mut` (r1, r2 không dùng nữa nên hợp lệ).
    let r3 = &mut s;
    r3.push('?');
    println!("{r3}");
    // Nhưng giữ `&` trong khi `&mut` còn sống là LỖI: ngăn đọc dữ liệu đang bị sửa dở.

    // 8. Lifetime và lát cắt.
    let t1 = String::from("ngắn");
    let t2 = String::from("dài hơn nhiều");
    println!("dài nhất: {}", longest(&t1, &t2));
    let cau = String::from("trạm xăng số một");
    println!("từ đầu: {}", first_word(&cau));

    // 9. Vec cũng tuân luật: truyền vào hàm là move, muốn dùng tiếp thì truyền `&`.
    let danh_sach = vec![String::from("a"), String::from("b")];
    let tong_do_dai: usize = danh_sach.iter().map(|s| s.len()).sum(); // iter() mượn
    println!("{danh_sach:?} / {tong_do_dai}");

    // 10. Vì sao quan trọng với dự án: khi gửi dữ liệu sang LUỒNG khác, dữ liệu phải thuộc
    //     về luồng đó (move), nếu không compiler từ chối. Xem bài 8.

    // CHECKLIST KHI GẶP LỖI "borrow of moved value" / "cannot borrow as mutable":
    //   - Có cần sở hữu không? Nếu chỉ đọc thì đổi tham số sang `&T`.
    //   - Thật sự cần hai bản? Thì `.clone()`.
    //   - Cần sửa từ nhiều nơi? Xem `Arc<Mutex<T>>` ở bài 8.

    // BÀI TẬP:
    // 1. Viết `fn count_vowels(s: &str) -> usize` và gọi với chuỗi vẫn dùng được sau đó.
    // 2. Cố tình tạo lỗi mượn: `let r = &s; s.push('x'); println!("{r}");` rồi đọc thông báo lỗi.
}
