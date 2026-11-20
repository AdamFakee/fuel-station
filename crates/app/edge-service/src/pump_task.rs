//! Chạy một trụ: [`PumpWorker`] gom luồng sự kiện xác thực với bộ điều khiển, và hàm tạo thread cho chế độ chạy thật.
//!
//! Một **bước** của worker (`step`) là: lấy các sự kiện xác thực đang chờ (chờ tối đa `wait` cho sự kiện đầu tiên), rồi cho bộ điều khiển chạy một nhịp
//! (`tick`: hỏi trạng thái, kiểm tra hết hạn). Chế độ **thread** lặp bước này mỗi 200 ms trong một thread riêng của trụ; chế độ **inline** (test) để bên ngoài gọi
//! từng bước, nên kết quả xác định và không cần `sleep`.
//!
//! Cô lập: mỗi trụ một thread, nên một trụ treo hay lỗi không chặn trụ khác; thread chỉ chạm các port, không chạm trụ khác.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use station_core::DurationMs;
use station_ports::identity_source::IdentitySource;
use topology_planner::PumpActivity;

use crate::pump_controller::PumpController;

/// Số sự kiện xác thực xử lý tối đa trong một bước (để `tick` không bị bỏ đói nếu có dồn ứ).
const MAX_EVENTS_PER_STEP: usize = 16;
/// Chờ tối đa mỗi lần hỏi luồng sự kiện trong chế độ thread.
const THREAD_WAIT: DurationMs = DurationMs(200);

/// Một trụ đang chạy: luồng sự kiện xác thực và bộ điều khiển.
pub struct PumpWorker {
    controller: PumpController,
    source: Box<dyn IdentitySource>,
}

impl PumpWorker {
    /// Ghép luồng sự kiện với bộ điều khiển (đã `startup`).
    #[must_use]
    pub fn new(controller: PumpController, source: Box<dyn IdentitySource>) -> Self {
        Self { controller, source }
    }

    /// Bộ điều khiển (chỉ đọc).
    #[must_use]
    pub const fn controller(&self) -> &PumpController {
        &self.controller
    }

    /// Một bước: sự kiện xác thực đang chờ, rồi một nhịp của bộ điều khiển.
    pub fn step(&mut self, wait: DurationMs) {
        let mut wait = wait;
        for _ in 0..MAX_EVENTS_PER_STEP {
            match self.source.next_event(wait) {
                Ok(Some(event)) => {
                    self.controller.on_identity(event);
                    wait = DurationMs(0); // các sự kiện sau đó chỉ lấy cái đã có sẵn
                }
                Ok(None) => break,
                Err(error) => {
                    // Adapter tự nối lại ở lần gọi sau; ở đây chỉ báo và nghỉ một chút để không quay vòng.
                    log::warn!(
                        "trụ {}: luồng sự kiện lỗi: {error}",
                        self.controller.identity().pump.0
                    );
                    if wait.0 > 0 {
                        thread::sleep(Duration::from_millis(wait.0.min(THREAD_WAIT.0)));
                    }
                    break;
                }
            }
        }
        self.controller.tick();
    }

    /// Khóa trụ và dừng (hủy phiên đang có).
    pub fn shutdown(&mut self) {
        self.controller.shutdown();
    }
}

/// Hoạt động của trụ, chia sẻ giữa thread của trụ (ghi) và `topology_task` (đọc).
pub type ActivityCell = Arc<Mutex<PumpActivity>>;

/// Chạy `worker` trong một thread riêng cho tới khi `stop` được bật, rồi khóa trụ.
pub fn spawn_thread(
    mut worker: PumpWorker,
    stop: Arc<AtomicBool>,
    activity: ActivityCell,
) -> JoinHandle<()> {
    thread::spawn(move || {
        while !stop.load(Ordering::Relaxed) {
            worker.step(THREAD_WAIT);
            if let Ok(mut cell) = activity.lock() {
                *cell = worker.controller().activity();
            }
        }
        worker.shutdown();
    })
}
