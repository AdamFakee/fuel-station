//! Điểm vào của `edge-service`. Chỉ dựng cấu hình rồi gọi `wiring`; không chứa logic.
//!
//! Việc của `main`: đọc cấu hình, mở DB, ghép các adapter vào port, chạy dịch vụ cho tới khi nhận tín hiệu tắt (Ctrl+C), rồi dừng sạch
//! (các trụ được khóa van trước khi thoát).
//!
//! **Server chưa có:** nguồn danh mục và nơi nhận dữ liệu đi đang là bản giả của `adapter-cloud-http` (300 tài xế, 150 xe, 3 trụ).
//! Khi có server, chỉ thay hai dòng dựng `master` và `cloud` bên dưới.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use adapter_cloud_http::{FileMasterData, MockCloudSink, MockConfig, MockMasterData};
use adapter_sqlite::SqliteStore;
use edge_service::config::EdgeConfig;
use edge_service::real_devices::RealDevices;
use edge_service::system_clock::SystemClock;
use edge_service::topology_task::ExecutionMode;
use edge_service::wiring::{EdgeService, Ports};
use log::{LevelFilter, Log, Metadata, Record};
use station_ports::master_data_source::MasterDataSource;

/// Bộ ghi log tối giản ra stderr.
struct StderrLogger {
    level: LevelFilter,
}

impl Log for StderrLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= self.level
    }

    #[allow(
        clippy::print_stderr,
        reason = "đây chính là bộ ghi log ra stderr của chương trình"
    )]
    fn log(&self, record: &Record<'_>) {
        if self.enabled(record.metadata()) {
            eprintln!("[{:<5}] {}", record.level(), record.args());
        }
    }

    fn flush(&self) {}
}

fn init_logging() {
    let level = match std::env::var("EDGE_LOG").as_deref() {
        Ok("debug") => LevelFilter::Debug,
        Ok("warn") => LevelFilter::Warn,
        Ok("error") => LevelFilter::Error,
        _ => LevelFilter::Info,
    };
    if log::set_boxed_logger(Box::new(StderrLogger { level })).is_ok() {
        log::set_max_level(level);
    }
}

fn run() -> Result<(), String> {
    let path = std::env::args()
        .nth(1)
        .map_or_else(|| PathBuf::from("edge.conf"), PathBuf::from);
    let config = EdgeConfig::load(&path).map_err(|error| error.to_string())?;
    log::info!(
        "trạm {} (server {}), dữ liệu ở {}",
        config.station_id,
        config.server_url,
        config.data_dir.display()
    );

    std::fs::create_dir_all(&config.data_dir)
        .map_err(|error| format!("không tạo được thư mục dữ liệu: {error}"))?;
    let store = Arc::new(
        SqliteStore::open(&config.data_dir.join("edge.db"))
            .map_err(|error| format!("không mở được DB: {error}"))?,
    );
    let clock = Arc::new(SystemClock);

    // Server chưa có: nguồn danh mục là tệp catalog (do dev-console sửa) nếu có catalog_file, không thì dữ liệu giả.
    let master: Arc<dyn MasterDataSource> = match &config.catalog_file {
        Some(path) => {
            log::info!("danh mục lấy từ tệp {}", path.display());
            Arc::new(FileMasterData::new(path))
        }
        None => {
            log::info!("danh mục lấy từ dữ liệu giả (chưa đặt catalog_file)");
            Arc::new(MockMasterData::new(&MockConfig::default()))
        }
    };

    let ports = Ports {
        clock: clock.clone(),
        directory: store.clone(),
        audit: store.clone(),
        sales: store.clone(),
        outbox: store.clone(),
        repo: store,
        master,
        cloud: Arc::new(MockCloudSink::new()),
    };
    let devices = Arc::new(RealDevices::new(clock, config.utc_offset_minutes));
    let mut service = EdgeService::new(
        ports,
        devices,
        ExecutionMode::Threaded,
        &config.service_settings(),
    );

    let stop = Arc::new(AtomicBool::new(false));
    let handler_stop = Arc::clone(&stop);
    ctrlc::set_handler(move || handler_stop.store(true, Ordering::Relaxed))
        .map_err(|error| format!("không cài được bộ bắt Ctrl+C: {error}"))?;

    log::info!("bắt đầu chạy (Ctrl+C để dừng)");
    service.run(&stop, config.step_interval());
    log::info!("đã dừng");
    Ok(())
}

fn main() -> ExitCode {
    init_logging();
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            log::error!("{message}");
            ExitCode::FAILURE
        }
    }
}
