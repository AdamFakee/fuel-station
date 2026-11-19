// ============================================================================
// BÀI HỌC: STRUCT, TRAIT VÀ IMPL LÀ GÌ?
// 1. struct = Thể xác (chỉ chứa data)
// 2. trait  = Kỹ năng / Bản hợp đồng Interface
// 3. impl   = Dạy cho struct thực hiện kỹ năng của trait
// ============================================================================

// ============================================================================
// PHẦN 1: GENERIC TRAIT (Quan hệ 1 - Nhiều: 1 struct trả về NHIỀU kiểu)
// ============================================================================

// Trait nhận kiểu Generic T: "Cảm biến có thể đọc ra kiểu T bất kỳ"
trait MultiSensor<T> {
    fn read(&self) -> T;
}

// Struct này chỉ là cái vỏ (thể xác)
struct SmartSensor {
    ten: &'static str,
}

// LẦN 1: Dạy cho SmartSensor kỹ năng đọc ra số thực f64 (để tính toán)
impl MultiSensor<f64> for SmartSensor {
    fn read(&self) -> f64 {
        25.75
    }
}

// LẦN 2: Dạy cho CÙNG SmartSensor đó kỹ năng đọc ra chuỗi String (để in màn hình)
impl MultiSensor<String> for SmartSensor {
    fn read(&self) -> String {
        format!("Cảm biến '{}' báo nhiệt độ: 25.75 °C", self.ten)
    }
}

// LẦN 3: Dạy cho SmartSensor đọc ra mảng byte Vec<u8> (để gửi qua cổng COM/Serial)
impl MultiSensor<Vec<u8>> for SmartSensor {
    fn read(&self) -> Vec<u8> {
        vec![0x19, 0x4B] // Mã byte thô
    }
}

// ============================================================================
// PHẦN 2: ASSOCIATED TYPE TRAIT (Quan hệ 1 - 1: Cố định chặt chẽ)
// ============================================================================

// Trait có kiểu liên kết: "Mỗi cảm biến CHỈ ĐƯỢC PHÉP có ĐÚNG 1 kiểu đo duy nhất"
trait DedicatedSensor {
    type Reading; // Abstract type (chưa biết kiểu gì, struct tự điền)

    fn read_fixed(&self) -> Self::Reading;
}

// Cảm biến đo mức xăng bồn
struct FuelLevelSensor;

impl DedicatedSensor for FuelLevelSensor {
    type Reading = f64; // Cố định: Thước đo bồn xăng thì vĩnh viễn đo ra số lít (f64)

    fn read_fixed(&self) -> Self::Reading {
        5000.0 // 5000 lít
    }
}

// ============================================================================
// HÀM MAIN CHẠY THỬ
// ============================================================================

fn main() {
    println!("=== PHẦN 1: Generic Trait MultiSensor<T> (1 struct đọc ra nhiều kiểu) ===");
    let smart = SmartSensor { ten: "Cảm biến Bồn 1" };

    // 1. Đòi lấy số f64:
    let so_f64: f64 = smart.read();
    println!("1. Đọc dạng số f64   : {}", so_f64);

    // 2. Đòi lấy chuỗi String:
    let chuoi: String = smart.read();
    println!("2. Đọc dạng chuỗi    : {}", chuoi);

    // 3. Đòi lấy mảng byte:
    let bytes: Vec<u8> = smart.read();
    println!("3. Đọc dạng byte thô : {:?}\n", bytes);

    println!("=== PHẦN 2: Associated Type (Quan hệ 1-1 cố định) ===");
    let fuel = FuelLevelSensor;
    let lit = fuel.read_fixed();
    println!("Mức xăng bồn đo được : {} Lít", lit);
}
