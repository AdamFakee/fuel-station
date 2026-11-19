//! BÀI 3 — struct, enum và match (xương sống của FSM)
//!
//! Chạy:  cargo run -p lessons --example l03_struct_enum_match

// ---------------------------------------------------------------------------
// struct: gom dữ liệu liên quan
// ---------------------------------------------------------------------------

/// `derive` tự sinh code: Debug (in {:?}), Clone (nhân bản), PartialEq (so sánh ==).
#[derive(Debug, Clone, PartialEq)]
struct Pump {
    serial: u32,
    name: String,
    total_ml: u64,
}

// `impl` gắn hàm vào kiểu.
impl Pump {
    /// Hàm "tạo mới": không có `self`, gọi bằng `Pump::new(...)`.
    fn new(serial: u32, name: &str) -> Self {
        Self {
            serial,
            name: name.to_string(),
            total_ml: 0,
        }
    }

    /// `&mut self`: được SỬA đối tượng.
    fn add(&mut self, ml: u64) {
        self.total_ml += ml;
    }

    /// `&self`: chỉ ĐỌC.
    fn liters(&self) -> f64 {
        self.total_ml as f64 / 1000.0
    }

    /// `self`: lấy QUYỀN SỞ HỮU, sau khi gọi thì đối tượng không dùng được nữa.
    fn into_name(self) -> String {
        self.name
    }
}

/// Newtype: bọc một số để tránh nhầm đơn vị (ml hay lít?).
#[derive(Debug, Clone, Copy)]
struct Milliliters(u32);

/// Giá trị mặc định cho các trường: `..Default::default()` điền phần còn lại.
#[derive(Debug, Default)]
struct Settings {
    poll_ms: u32,
    name: String,
    enabled: bool,
}

// ---------------------------------------------------------------------------
// enum: một giá trị chỉ có thể là MỘT trong các lựa chọn
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeviceState {
    Init,
    Idle,
    Pumping,
    Finished,
}

/// Mỗi lựa chọn có thể mang dữ liệu riêng. Đây là điểm mạnh nhất của Rust.
#[derive(Debug)]
enum Command {
    Lock,
    Unlock { limit_ml: u32 },
    Rename(String),
}

fn describe(cmd: &Command) -> String {
    // `match` bắt buộc xử lý hết các lựa chọn: thêm lựa chọn mới mà quên xử lý là lỗi biên dịch.
    match cmd {
        Command::Lock => "khoá cột bơm".to_string(),
        Command::Unlock { limit_ml } if *limit_ml > 50_000 => {
            format!("mở khoá, nhưng {limit_ml} ml quá lớn!")
        }
        Command::Unlock { limit_ml } => format!("mở khoá, tối đa {limit_ml} ml"),
        Command::Rename(name) => format!("đổi tên thành '{name}'"),
    }
}

fn is_busy(state: DeviceState) -> bool {
    matches!(state, DeviceState::Pumping) // `matches!`: so khớp nhanh, trả bool
}

fn main() {
    // ----- struct -----
    let mut pump = Pump::new(1234, "Cột 1");
    pump.add(1_500);
    pump.add(2_000);
    println!("{:?}", pump);
    println!("đã bơm {:.1} lít", pump.liters());

    let backup = pump.clone(); // nhân bản (hai bản độc lập)
    println!("giống nhau: {}", backup == pump);

    let name = pump.into_name(); // `pump` đã bị "lấy đi", không dùng được nữa
    println!("tên: {name}");
    // println!("{}", pump.serial); // LỖI: borrow of moved value. Thử bỏ comment.

    let ml = Milliliters(2500);
    println!("{ml:?}, giá trị bên trong: {}", ml.0);

    let settings = Settings {
        poll_ms: 200,
        ..Default::default()
    };
    println!("{settings:?}");
    println!(
        "poll {} ms, tên rỗng: {}, bật: {}",
        settings.poll_ms,
        settings.name.is_empty(),
        settings.enabled
    );

    // ----- enum + match -----
    let state = DeviceState::Pumping;
    println!("{state:?} bận: {}", is_busy(state));
    println!(
        "{:?}",
        [DeviceState::Init, DeviceState::Idle, DeviceState::Finished]
    );

    let commands = [
        Command::Lock,
        Command::Unlock { limit_ml: 20_000 },
        Command::Unlock { limit_ml: 80_000 },
        Command::Rename("Cột A".to_string()),
    ];
    for cmd in &commands {
        println!("{}", describe(cmd));
    }

    // `if let`: chỉ quan tâm MỘT trường hợp.
    if let Command::Unlock { limit_ml } = &commands[1] {
        println!("lệnh mở khoá với giới hạn {limit_ml}");
    }

    // BÀI TẬP:
    // 1. Thêm trường `price_per_liter: u32` vào Pump và hàm `revenue(&self) -> u64`.
    // 2. Thêm `Command::Reset` rồi xem trình biên dịch báo thiếu nhánh ở `describe`.
}
