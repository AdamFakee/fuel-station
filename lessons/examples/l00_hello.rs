//! BÀI 0 — Chương trình đầu tiên và cách in ra màn hình
//!
//! Chạy:  cargo run -p lessons --example l00_hello
//!
//! Mỗi file trong thư mục `examples/` là một chương trình độc lập có hàm `main`.
//! Mở file này, đọc từng dòng, chạy, rồi tự sửa thử và chạy lại.

fn main() {
    // `println!` có dấu `!` vì là "macro". Nó in ra một dòng.
    println!("Xin chào, trạm xăng!");

    // `let` tạo biến. Mặc định biến KHÔNG đổi được.
    let ten = "Cột 1";
    let so_lit = 20;

    // `{tên_biến}` chèn giá trị biến vào chuỗi.
    println!("{ten} đã bơm {so_lit} lít");

    // `{}` chèn lần lượt các đối số phía sau.
    println!("{} + {} = {}", 1, 2, 1 + 2);

    // `{:?}` in theo kiểu "debug": xem được cấu trúc bên trong (rất hay dùng khi gỡ lỗi).
    println!("{:?}", vec![1, 2, 3]);

    // Định dạng số.
    println!("{:.2}", 20.45678); // 2 chữ số thập phân
    println!("{:05}|{:>6}|{:<6}|", 42, "ab", "cd"); // đệm số 0, căn phải, căn trái
    println!("{:02X}", 255); // hex 2 chữ số: FF (sẽ dùng nhiều khi đọc byte RS-485)

    // BÀI TẬP:
    // 1. In tên bạn và tuổi bằng hai biến.
    // 2. In số 7 dạng nhị phân với 8 chữ số: {:08b}
}
