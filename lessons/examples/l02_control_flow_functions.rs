//! BÀI 2 — Hàm và điều khiển luồng (if, vòng lặp, match số)
//!
//! Chạy:  cargo run -p lessons --example l02_control_flow_functions

/// Hàm: tham số phải ghi kiểu. Dòng CUỐI không có dấu `;` chính là giá trị trả về.
fn cong(a: i32, b: i32) -> i32 {
    a + b
}

/// `return` dùng để thoát sớm.
fn phan_loai(ml: u32) -> &'static str {
    if ml == 0 {
        return "chưa bơm";
    }
    if ml < 5_000 {
        "ít"
    } else if ml < 30_000 {
        "vừa"
    } else {
        "nhiều"
    }
}

/// Trả về nhiều giá trị bằng tuple.
fn chia_lay_du(a: u32, b: u32) -> (u32, u32) {
    (a / b, a % b)
}

fn tinh_tien(ml: u32, don_gia_moi_lit: u32) -> u64 {
    u64::from(ml) * u64::from(don_gia_moi_lit) / 1000
}

fn main() {
    println!("cong = {}", cong(2, 3));
    println!("{}", phan_loai(0));
    println!("{}", phan_loai(12_000));
    let (thuong, du) = chia_lay_du(17, 5);
    println!("17 / 5 = {thuong} dư {du}");
    println!("tiền = {}", tinh_tien(2_500, 20_000));

    // 1. `if` là BIỂU THỨC: có giá trị, gán được cho biến (hai nhánh phải cùng kiểu).
    let ml = 1_200;
    let trang_thai = if ml > 0 { "đang bơm" } else { "chờ" };
    println!("{trang_thai}");

    // 2. `loop`: lặp vô hạn, thoát bằng `break` (có thể trả giá trị).
    let mut dem = 0;
    let ket_qua = loop {
        dem += 1;
        if dem == 5 {
            break dem * 10;
        }
    };
    println!("loop trả về {ket_qua}");

    // 3. `while`: lặp khi điều kiện đúng.
    let mut con_lai = 3;
    while con_lai > 0 {
        println!("còn {con_lai}");
        con_lai -= 1;
    }

    // 4. `for` với khoảng (range).
    for i in 0..3 {
        print!("{i} "); // 0 1 2 (không gồm 3)
    }
    println!();
    for i in 0..=3 {
        print!("{i} "); // 0 1 2 3 (gồm 3)
    }
    println!();
    for i in (0..10).step_by(3) {
        print!("{i} "); // 0 3 6 9
    }
    println!();
    for i in (1..=3).rev() {
        print!("{i} "); // 3 2 1
    }
    println!();

    // 5. `for` trên mảng: mượn từng phần tử bằng `&`.
    let danh_sach = [10, 20, 30];
    for x in &danh_sach {
        print!("{x} ");
    }
    println!();
    for (vi_tri, x) in danh_sach.iter().enumerate() {
        print!("[{vi_tri}]={x} ");
    }
    println!();

    // 6. `match` trên số: phải bao phủ MỌI trường hợp (`_` là "còn lại").
    for ml in [0, 500, 3_000, 90_000] {
        let nhan = match ml {
            0 => "không",
            1..=999 => "dưới 1 lít",
            1_000..=9_999 => "1 đến 9 lít",
            _ => "từ 10 lít",
        };
        println!("{ml} ml -> {nhan}");
    }
    let thu = 3;
    let la_cuoi_tuan = match thu {
        6 | 7 => true, // nhiều giá trị
        _ => false,
    };
    println!("cuối tuần: {la_cuoi_tuan}");

    // 7. Nhãn vòng lặp: thoát vòng ngoài.
    'ngoai: for cot in 1..=3 {
        for voi in 1..=3 {
            if cot * voi == 4 {
                println!("dừng ở cột {cot} vòi {voi}");
                break 'ngoai;
            }
        }
    }

    // BÀI TẬP:
    // 1. Viết hàm `la_so_chan(n: i32) -> bool`.
    // 2. In bảng cửu chương 3 bằng `for`.
    // 3. Viết hàm tổng các số từ 1 đến n bằng `while`.
}
