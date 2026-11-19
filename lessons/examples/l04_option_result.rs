//! BÀI 4 — Option, Result và xử lý lỗi (Rust không có null, không có exception)
//!
//! Chạy:  cargo run -p lessons --example l04_option_result

use std::fmt;
use std::num::ParseIntError;

const MAX_LIMIT_ML: u32 = 100_000;

// ---------------------------------------------------------------------------
// Option<T>: "có giá trị" (Some) hoặc "không có" (None). Thay cho null.
// ---------------------------------------------------------------------------

fn find_serial(list: &[u32], serial: u32) -> Option<usize> {
    list.iter().position(|&s| s == serial)
}

// ---------------------------------------------------------------------------
// Result<T, E>: thành công (Ok) hoặc lỗi (Err). Thay cho exception.
// ---------------------------------------------------------------------------

/// Kiểu lỗi của riêng ứng dụng: một enum liệt kê các lý do thất bại.
#[derive(Debug)]
enum AppError {
    Empty,
    Parse(ParseIntError),
    TooBig { ml: u32, max: u32 },
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            AppError::Empty => write!(f, "chưa nhập số lít"),
            AppError::Parse(e) => write!(f, "không phải số: {e}"),
            AppError::TooBig { ml, max } => write!(f, "{ml} ml vượt tối đa {max} ml"),
        }
    }
}

impl std::error::Error for AppError {}

/// Cho phép `?` tự đổi ParseIntError thành AppError.
impl From<ParseIntError> for AppError {
    fn from(e: ParseIntError) -> Self {
        println!("AppError::from(e) e = {:?}", e);
        AppError::Parse(e)
    }
}

fn validate_limit(text: &str) -> Result<u32, AppError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(AppError::Empty);
    }
    // Dấu `?`: nếu là Err thì thoát hàm ngay và trả lỗi đó; nếu Ok thì lấy giá trị ra.
    let ml: u32 = text.parse()?;
    if ml > MAX_LIMIT_ML {
        return Err(AppError::TooBig {
            ml,
            max: MAX_LIMIT_ML,
        });
    }
    Ok(ml)
}

fn main() {
    // ----- Option -----
    let serials = [1001, 1002, 1234];
    println!("{:?}", find_serial(&serials, 1234)); // Some(2)
    println!("{:?}", find_serial(&serials, 9999)); // None

    // Cách lấy giá trị ra khỏi Option:
    match find_serial(&serials, 1002) {
        Some(i) => println!("tìm thấy ở vị trí {i}"),
        None => println!("không có"),
    }
    if let Some(i) = find_serial(&serials, 1001) {
        println!("if let: vị trí {i}");
    }
    let vi_tri = find_serial(&serials, 9999).unwrap_or(0); // giá trị dự phòng
    println!("unwrap_or: {vi_tri}");
    let gap_doi = find_serial(&serials, 1234).map(|i| i * 2); // biến đổi giá trị bên trong
    println!("map: {gap_doi:?}");
    // `unwrap()` / `expect("...")`: lấy luôn, nếu None thì CHƯƠNG TRÌNH PANIC (sập).
    // Chỉ dùng khi chắc chắn, hoặc trong test, hoặc ví dụ.

    // ----- Result -----
    for input in ["20000", "  500 ", "", "abc", "250000", "-5"] {
        match validate_limit(input) {
            Ok(ml) => println!("{input:?} -> hợp lệ {ml} ml"),
            Err(e) => println!("{input:?} -> lỗi: {e}"),
        }
    }

    // Một số cách dùng Result gọn hơn:
    let a: Result<u32, _> = "42".parse::<u32>();
    println!("{a:?}");
    println!("is_ok: {}, is_err: {}", a.is_ok(), a.is_err());
    let b = "xyz".parse::<u32>().unwrap_or(0);
    println!("unwrap_or: {b}");
    let c = "7".parse::<u32>().ok(); // Result -> Option (bỏ thông tin lỗi)
    println!("ok(): {c:?}");

    // Đổi Option thành Result để báo lỗi có nghĩa:
    let r: Result<usize, String> =
        find_serial(&serials, 5).ok_or("không có serial này".to_string());
    println!("{r:?}");

    // QUY TẮC: trong code thật, hàm nào có thể thất bại thì trả Result; để nơi gọi quyết định.

    // BÀI TẬP:
    // 1. Viết `parse_liters("12.5") -> Result<u32, AppError>` trả số ml (12500).
    // 2. Thử bỏ `impl From<ParseIntError> for AppError` và xem `?` báo lỗi gì.
}
