//! BÀI TẬP 1: biến, hàm, vòng lặp (ôn bài l01, l02)
//!
//! Thay mọi `todo!()` bằng code thật cho đến khi test xanh.
//! Chạy:  cargo test -p sandbox ex01
//! Đáp án tham khảo (xem sau khi đã tự làm): sandbox/solutions/ex01_basics.rs.txt

/// Trả về `true` nếu `n` là số chẵn.
pub fn is_even(n: i32) -> bool {
    todo!("gợi ý: toán tử % (chia lấy dư)")
}

/// Tổng 1 + 2 + ... + n bằng vòng `while`. `sum_to(0)` là 0.
pub fn sum_to(n: u32) -> u32 {
    todo!("gợi ý: biến `mut` cho tổng, biến `mut` đếm, while đếm <= n")
}

/// Thành tiền = ml * đơn giá mỗi lít / 1000. Dùng `u64` để không tràn số.
pub fn amount(ml: u32, price_per_liter: u32) -> u64 {
    todo!("gợi ý: u64::from(ml) * u64::from(price_per_liter) / 1000")
}

/// 0 là "chưa bơm"; dưới 5_000 ml là "ít"; dưới 30_000 ml là "vừa"; từ 30_000 ml là "nhiều".
pub fn classify(ml: u32) -> &'static str {
    todo!("gợi ý: if / else if, hoặc match với khoảng 1..=4_999")
}

// ================= TEST (đừng sửa phần dưới) =================
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn even_numbers() {
        assert!(is_even(4));
        assert!(is_even(0));
        assert!(is_even(-4));
        assert!(!is_even(7));
        assert!(!is_even(-3));
    }

    #[test]
    fn sums() {
        assert_eq!(sum_to(0), 0);
        assert_eq!(sum_to(1), 1);
        assert_eq!(sum_to(10), 55);
        assert_eq!(sum_to(100), 5050);
    }

    #[test]
    fn money() {
        assert_eq!(amount(2_500, 20_000), 50_000);
        assert_eq!(amount(0, 20_000), 0);
        assert_eq!(amount(1, 1_000), 1);
        // Không được tràn số với giá trị lớn:
        assert_eq!(amount(u32::MAX, u32::MAX), 18_446_744_065_119_617);
    }

    #[test]
    fn classes() {
        assert_eq!(classify(0), "chưa bơm");
        assert_eq!(classify(1), "ít");
        assert_eq!(classify(4_999), "ít");
        assert_eq!(classify(5_000), "vừa");
        assert_eq!(classify(29_999), "vừa");
        assert_eq!(classify(30_000), "nhiều");
    }
}
