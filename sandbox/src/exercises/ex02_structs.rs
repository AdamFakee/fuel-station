//! BÀI TẬP 2: struct, impl, &self / &mut self (ôn bài l03)
//!
//! Chạy:  cargo test -p sandbox ex02
//! Đáp án tham khảo: sandbox/solutions/ex02_structs.rs.txt

#[derive(Debug, Clone, PartialEq)]
pub struct Pump {
    pub name: String,
    pub total_ml: u64,
    pub price_per_liter: u32,
}

impl Pump {
    /// Tạo cột bơm mới với tổng đã bơm bằng 0.
    pub fn new(name: &str, price_per_liter: u32) -> Self {
        todo!("gợi ý: tạo struct bằng Self kèm các trường, name.to_string() để có String")
    }

    /// Cộng thêm `ml` vào tổng đã bơm. (Cần `&mut self`.)
    pub fn add(&mut self, ml: u64) {
        todo!()
    }

    /// Doanh thu = tổng ml * đơn giá mỗi lít / 1000. (Chỉ đọc: `&self`.)
    pub fn revenue(&self) -> u64 {
        todo!()
    }

    /// Đổi tên bằng chuỗi mới (nhận quyền sở hữu `String`).
    pub fn rename(&mut self, name: String) {
        todo!()
    }
}

// ================= TEST (đừng sửa phần dưới) =================
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_pump_starts_empty() {
        let p = Pump::new("Cột 1", 20_000);
        assert_eq!(p.name, "Cột 1");
        assert_eq!(p.total_ml, 0);
        assert_eq!(p.price_per_liter, 20_000);
    }

    #[test]
    fn add_accumulates() {
        let mut p = Pump::new("Cột 1", 20_000);
        p.add(1_500);
        p.add(2_000);
        assert_eq!(p.total_ml, 3_500);
    }

    #[test]
    fn revenue_is_computed_from_total() {
        let mut p = Pump::new("Cột 1", 20_000);
        assert_eq!(p.revenue(), 0);
        p.add(3_500);
        assert_eq!(p.revenue(), 70_000);
    }

    #[test]
    fn rename_changes_name_only() {
        let mut p = Pump::new("Cột 1", 20_000);
        p.add(100);
        p.rename(String::from("Cột A"));
        assert_eq!(p.name, "Cột A");
        assert_eq!(p.total_ml, 100);
    }
}
