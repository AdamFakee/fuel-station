//! Điểm vào của `edge-service`. Chỉ dựng cấu hình rồi gọi `wiring`; không chứa logic.
//!
//! Việc của `main`: đọc cấu hình, mở DB, ghép các adapter vào port, chạy dịch vụ cho tới khi nhận tín hiệu tắt (Ctrl+C), rồi dừng sạch
//! (các trụ được khóa van trước khi thoát).
//!
//! **Server chưa có:** nguồn danh mục và nơi nhận dữ liệu đi đang là bản giả của `adapter-cloud-http` (300 tài xế, 150 xe, 3 trụ).
//! Khi có server, chỉ thay hai dòng dựng `master` và `cloud` bên dưới.

use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use adapter_cloud_http::{
    FileMasterData, HttpCloudSink, HttpMasterData, HttpSettings, MockCloudSink, MockConfig,
    MockMasterData,
};
use adapter_sqlite::SqliteStore;
use edge_service::config::EdgeConfig;
use edge_service::real_devices::RealDevices;
use edge_service::system_clock::SystemClock;
use edge_service::topology_task::ExecutionMode;
use edge_service::wiring::{EdgeService, Ports};
use log::{LevelFilter, Log, Metadata, Record};
use station_core::TimeMs;
use station_ports::cloud_sink::CloudSink;
use station_ports::master_data_source::MasterDataSource;
use station_ports::outbox_queue::OutboxQueue;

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
    let path = edge_service::config::resolve_conf_path(
        std::env::args().nth(1),
        std::env::var("EDGE_CONF").ok(),
        Path::new("edge.conf").exists(),
        std::env::var("ProgramData").ok().as_deref(),
    );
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

    // Nguồn danh mục: tệp catalog (do dev-console sửa) nếu có catalog_file; không thì server thật (cloud = http); không thì dữ liệu giả.
    let http = HttpSettings::new(&config.server_url, config.token.clone());
    let master: Arc<dyn MasterDataSource> = match (&config.catalog_file, config.cloud_http) {
        (Some(path), _) => {
            log::info!("danh mục lấy từ tệp {}", path.display());
            Arc::new(FileMasterData::new(path))
        }
        (None, true) => {
            log::info!("danh mục lấy từ server {}", config.server_url);
            Arc::new(HttpMasterData::new(http.clone()))
        }
        (None, false) => {
            log::info!("danh mục lấy từ dữ liệu giả (chưa đặt catalog_file hay cloud = http)");
            Arc::new(MockMasterData::new(&MockConfig::default()))
        }
    };
    // Nơi nhận dữ liệu đi: server thật khi cloud = http, không thì bản giả.
    let http_sink = config.cloud_http.then(|| {
        log::info!("dữ liệu đi gửi lên server {}", config.server_url);
        Arc::new(HttpCloudSink::new(http))
    });
    let cloud: Arc<dyn CloudSink> = match &http_sink {
        Some(sink) => sink.clone(),
        None => Arc::new(MockCloudSink::new()),
    };

    let outbox_for_heartbeat = store.clone();
    let ports = Ports {
        clock: clock.clone(),
        directory: store.clone(),
        audit: store.clone(),
        sales: store.clone(),
        outbox: store.clone(),
        repo: store,
        master,
        cloud,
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

    // Công cụ điều khiển (dev-console) dừng dịch vụ êm bằng cách tạo tệp `stop.flag` trong thư mục dữ liệu: dừng như Ctrl+C
    // (các trụ được khóa van trước khi thoát). Tệp `edge.pid` cho biết dịch vụ đang chạy.
    let stop_flag = config.data_dir.join("stop.flag");
    let pid_file = config.data_dir.join("edge.pid");
    let _ = std::fs::remove_file(&stop_flag);
    let _ = std::fs::write(&pid_file, std::process::id().to_string());
    let watcher_stop = Arc::clone(&stop);
    let watcher_flag = stop_flag.clone();
    std::thread::spawn(move || {
        while !watcher_stop.load(Ordering::Relaxed) {
            if watcher_flag.exists() {
                log::info!("nhận lệnh dừng (stop.flag)");
                let _ = std::fs::remove_file(&watcher_flag);
                watcher_stop.store(true, Ordering::Relaxed);
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    });

    // Báo server biết trạm còn sống (trang theo dõi đồng bộ dựa vào đây). Chỉ khi nói chuyện với server thật.
    if let Some(sink) = http_sink {
        let heartbeat_stop = Arc::clone(&stop);
        std::thread::spawn(move || {
            let version = env!("CARGO_PKG_VERSION");
            while !heartbeat_stop.load(Ordering::Relaxed) {
                let pending = outbox_for_heartbeat
                    .due(TimeMs(u64::MAX), 10_000)
                    .map_or(0, |rows| rows.len());
                if let Err(error) = sink.heartbeat(pending, version, None) {
                    log::warn!("heartbeat lỗi: {error}");
                }
                for _ in 0..HEARTBEAT_SECONDS * 10 {
                    if heartbeat_stop.load(Ordering::Relaxed) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        });
    }

    // Công cụ điều khiển yêu cầu đồng bộ ngay (kéo danh mục, đẩy xuống máy chấm công, gửi giao dịch) bằng tệp `sync.flag`.
    let sync_flag = config.data_dir.join("sync.flag");
    let _ = std::fs::remove_file(&sync_flag);

    log::info!("bắt đầu chạy (Ctrl+C để dừng)");
    let interval = config.step_interval();
    while !stop.load(Ordering::Relaxed) {
        if sync_flag.exists() {
            let _ = std::fs::remove_file(&sync_flag);
            log::info!("nhận lệnh đồng bộ ngay (sync.flag)");
            service.sync_now();
        }
        service.step();
        std::thread::sleep(interval);
    }
    service.shutdown();
    let _ = std::fs::remove_file(&pid_file);
    log::info!("đã dừng");
    Ok(())
}

/// Chu kỳ báo còn sống lên server, giây.
const HEARTBEAT_SECONDS: u64 = 30;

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
