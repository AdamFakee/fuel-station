//! BÀI TẬP 4: Vec, HashMap, iterator (ôn bài l05)
//!
//! Chạy:  cargo test -p sandbox ex04
//! Đáp án tham khảo: sandbox/solutions/ex04_collections.rs.txt

use std::collections::HashMap;

/// Mỗi phần tử là (biển số, số ml của một lần đổ).
/// Trả về số LẦN đổ của từng biển số.
pub fn count_fills(fills: &[(&str, u32)]) -> HashMap<String, u32> {
    todo!("gợi ý: *map.entry(plate.to_string()).or_insert(0) += 1")
}

/// Các biển số có ÍT NHẤT MỘT lần đổ từ `min_ml` trở lên.
/// Kết quả không trùng lặp và sắp xếp tăng dần.
pub fn plates_over(fills: &[(&str, u32)], min_ml: u32) -> Vec<String> {
    todo!("gợi ý: iter().filter(..).map(..).collect(), rồi sort() và dedup()")
}

// ================= TEST (đừng sửa phần dưới) =================
#[cfg(test)]
mod tests {
    use super::*;

    const FILLS: [(&str, u32); 5] = [
        ("51A-111", 20_000),
        ("51B-222", 35_000),
        ("51A-111", 15_000),
        ("51B-222", 5_000),
        ("51C-333", 40_000),
    ];

    #[test]
    fn counts_per_plate() {
        let counts = count_fills(&FILLS);
        assert_eq!(counts.len(), 3);
        assert_eq!(counts["51A-111"], 2);
        assert_eq!(counts["51B-222"], 2);
        assert_eq!(counts["51C-333"], 1);
    }

    #[test]
    fn counts_of_empty_input() {
        assert!(count_fills(&[]).is_empty());
    }

    #[test]
    fn plates_with_big_fills() {
        assert_eq!(plates_over(&FILLS, 30_000), vec!["51B-222", "51C-333"]);
        assert_eq!(
            plates_over(&FILLS, 1),
            vec!["51A-111", "51B-222", "51C-333"]
        );
        assert!(plates_over(&FILLS, 100_000).is_empty());
    }
}
