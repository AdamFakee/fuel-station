//! BÀI 5 — Vec, HashMap, iterator và closure
//!
//! Chạy:  cargo run -p lessons --example l05_collections_iterators

use std::collections::HashMap;

struct Fill {
    plate: &'static str,
    ml: u32,
}

fn main() {
    // ----- Vec: mảng co giãn được -----
    let mut v = vec![30, 10, 20];
    v.push(40);
    println!("{v:?}, dài {}, phần tử đầu {}", v.len(), v[0]);
    println!("get(10) = {:?}", v.get(10)); // an toàn: trả Option thay vì panic
    v.sort();
    println!("sau sort: {v:?}");
    println!("lát cắt [1..3]: {:?}", &v[1..3]); // slice: mượn một đoạn
    println!("pop = {:?}, còn {v:?}", v.pop());

    // ----- HashMap: tra cứu theo khoá -----
    let mut serial_to_name: HashMap<u32, &str> = HashMap::new();
    serial_to_name.insert(1234, "Cột 1");
    serial_to_name.insert(5678, "Cột 2");
    println!("1234 -> {:?}", serial_to_name.get(&1234));
    println!("9999 -> {:?}", serial_to_name.get(&9999));

    // ----- Closure: hàm không tên, bắt được biến xung quanh -----
    let he_so = 2;
    let nhan_doi = |x: i32| x * he_so;
    println!("closure: {}", nhan_doi(21));

    // ----- Iterator: chuỗi biến đổi dữ liệu, rất hay dùng -----
    let so = [1, 2, 3, 4, 5, 6];
    let tong: i32 = so.iter().sum();
    let chan: Vec<i32> = so.iter().filter(|&&x| x % 2 == 0).cloned().collect();
    let binh_phuong: Vec<i32> = so.iter().map(|x| x * x).collect();
    println!("tổng {tong}, chẵn {chan:?}, bình phương {binh_phuong:?}");
    println!("có số >5? {}", so.iter().any(|&x| x > 5));
    println!("tất cả >0? {}", so.iter().all(|&x| x > 0));
    println!("lớn nhất: {:?}", so.iter().max());
    // fold(giá_trị_đầu, |tích_luỹ, phần_tử| ...): gộp cả dãy thành một giá trị (ở đây: tổng bình phương)
    println!("fold: {}", so.iter().fold(0, |acc, x| acc + x * x));
    println!(
        "zip: {:?}",
        so.iter().zip(["a", "b", "c"]).collect::<Vec<_>>()
    );
    println!(
        "take/skip: {:?}",
        so.iter().skip(1).take(3).collect::<Vec<_>>()
    );

    // ----- Ví dụ thực tế: tổng lít đổ theo từng xe -----
    let fills = [
        Fill {
            plate: "51A-111",
            ml: 20_000,
        },
        Fill {
            plate: "51B-222",
            ml: 35_000,
        },
        Fill {
            plate: "51A-111",
            ml: 15_000,
        },
        Fill {
            plate: "51B-222",
            ml: 5_000,
        },
        Fill {
            plate: "51C-333",
            ml: 40_000,
        },
    ];

    let mut totals: HashMap<&str, u32> = HashMap::new();
    for f in &fills {
        // `entry().or_insert(0)`: lấy ô của khoá này (tạo mới bằng 0 nếu chưa có) rồi cộng dồn.
        *totals.entry(f.plate).or_insert(0) += f.ml;
    }
    // HashMap KHÔNG có thứ tự, nên sắp xếp trước khi in.
    let mut rows: Vec<_> = totals.iter().collect();
    rows.sort();
    for (plate, ml) in rows {
        println!("{plate}: {:.1} lít", f64::from(*ml) / 1000.0);
    }

    let lon_nhat = fills.iter().max_by_key(|f| f.ml).map(|f| f.plate);
    println!("lần đổ nhiều nhất: {lon_nhat:?}");
    let tong_ml: u32 = fills.iter().map(|f| f.ml).sum();
    println!("tổng {} lít", tong_ml / 1000);

    // BÀI TẬP:
    // 1. In số lần đổ của mỗi xe (đếm bằng entry().or_insert(0)).
    // 2. Lọc ra các lần đổ trên 30 lít và in biển số.
}
