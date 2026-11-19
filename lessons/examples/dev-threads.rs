use std::sync::{Arc, Mutex};

fn main() {
    let counter = Arc::new(Mutex::new(100u32));

    // Thử gọi Arc::clone(counter) không có dấu & :
    let counter_clone = Arc::clone(counter);
}
