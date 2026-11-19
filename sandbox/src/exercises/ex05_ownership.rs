//! BÀI TẬP 5: sở hữu, mượn, lifetime (ôn bài l06)
//!
//! Chạy:  cargo test -p sandbox ex05
//! Đáp án tham khảo: sandbox/solutions/ex05_ownership.rs.txt

/// Đếm nguyên âm tiếng Anh (a, e, i, o, u, không phân biệt hoa thường).
/// Chỉ MƯỢN chuỗi (`&str`), người gọi vẫn dùng được chuỗi sau đó.
pub fn count_vowels(s: &str) -> usize {
    let a = ['a', 'e', 'i', 'o', 'u'];
    s.chars()
        .filter(|x| a.contains(&x.to_ascii_lowercase()))
        .count()
}

/// Trả về từ DÀI NHẤT (so theo `len()`); nếu nhiều từ bằng nhau thì lấy từ ĐẦU TIÊN.
/// Chuỗi rỗng trả về "". Kết quả là lát cắt mượn từ `s`, nên không cần `String` mới.
///
/// Chú ý: `max_by_key` trả về phần tử CUỐI khi bằng nhau, hãy cẩn thận.
pub fn longest_word(s: &str) -> &str {
    todo!("gợi ý: split_whitespace(), một biến `best` và so sánh độ dài")
}

/// Nối `suffix` vào cuối MỖI chuỗi trong danh sách (sửa tại chỗ, nên cần `&mut`).
pub fn append_all(list: &mut Vec<String>, suffix: &str) {
    todo!("gợi ý: vòng for trên list.iter_mut(), mỗi phần tử gọi push_str(suffix)")
}

// ================= TEST (đừng sửa phần dưới) =================
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vowels() {
        assert_eq!(count_vowels(""), 0);
        assert_eq!(count_vowels("Fuel Station"), 5);
        assert_eq!(count_vowels("AEIOU aeiou"), 10);
        assert_eq!(count_vowels("rhythm"), 0);
    }

    #[test]
    fn vowels_keeps_string_usable() {
        let s = String::from("pump");
        assert_eq!(count_vowels(&s), 1);
        assert_eq!(s, "pump"); // vẫn dùng được vì chỉ mượn
    }

    #[test]
    fn longest() {
        assert_eq!(longest_word("one three fifteen two"), "fifteen");
        assert_eq!(longest_word("aa bb cc"), "aa"); // bằng nhau: lấy từ đầu
        assert_eq!(longest_word(""), "");
        assert_eq!(longest_word("   "), "");
    }

    #[test]
    fn appends() {
        let mut list = vec![String::from("a"), String::from("b")];
        append_all(&mut list, "!");
        assert_eq!(list, vec!["a!", "b!"]);
        append_all(&mut list, "?");
        assert_eq!(list, vec!["a!?", "b!?"]);
    }
}
