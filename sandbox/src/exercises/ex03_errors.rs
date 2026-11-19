//! BÀI TẬP 3: Result, `?` và kiểu lỗi (ôn bài l04)
//!
//! Chạy:  cargo test -p sandbox ex03
//! Đáp án tham khảo: sandbox/solutions/ex03_errors.rs.txt

/// Đổi chuỗi số lít ra mililít.
///
/// - `"20"`   -> `Ok(20000)`
/// - `"12.5"` -> `Ok(12500)`
/// - `"0.05"` -> `Ok(50)`  (tối đa 3 chữ số sau dấu chấm)
/// - có khoảng trắng hai đầu thì bỏ đi (`" 3 "` -> `Ok(3000)`)
/// - sai định dạng, rỗng, số âm, quá 3 chữ số thập phân, hoặc không vừa `u32` -> `Err(lý do)`
pub fn parse_liters(text: &str) -> Result<u32, String> {
    todo!(
        "gợi ý: trim, split_once('.'), parse::<u32>() với map_err, \
         đệm phần thập phân cho đủ 3 chữ số (\"5\" -> 500), checked_mul / checked_add"
    )
}

// ================= TEST (đừng sửa phần dưới) =================
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_inputs() {
        assert_eq!(parse_liters("20"), Ok(20_000));
        assert_eq!(parse_liters("12.5"), Ok(12_500));
        assert_eq!(parse_liters("0.05"), Ok(50));
        assert_eq!(parse_liters("1.234"), Ok(1_234));
        assert_eq!(parse_liters(" 3 "), Ok(3_000));
        assert_eq!(parse_liters("0"), Ok(0));
    }

    #[test]
    fn invalid_inputs() {
        assert!(parse_liters("").is_err());
        assert!(parse_liters("   ").is_err());
        assert!(parse_liters("abc").is_err());
        assert!(parse_liters("-1").is_err());
        assert!(parse_liters("1.2345").is_err());
        assert!(parse_liters("1.2.3").is_err());
        assert!(parse_liters("1.x").is_err());
    }

    #[test]
    fn too_large_for_u32() {
        // 4294967 lít = 4_294_967_000 ml vẫn vừa u32; 4294968 lít thì tràn.
        assert_eq!(parse_liters("4294967"), Ok(4_294_967_000));
        assert!(parse_liters("4294968").is_err());
    }
}
