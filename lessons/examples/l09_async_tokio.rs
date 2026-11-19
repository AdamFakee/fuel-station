//! BÀI 9 — async / await và Tokio
//!
//! Chạy:  cargo run -p lessons --example l09_async_tokio
//!
//! Luồng (thread) vs task (async):
//!   - thread: do hệ điều hành lập lịch, nặng (~vài MB stack), vài chục cái là nhiều.
//!   - task  : do Tokio lập lịch trên vài thread, rất nhẹ, hàng nghìn cái cũng được.
//!
//! Chờ I/O (serial, mạng, timer) thì dùng async; tính toán nặng / gọi hàm chặn thì dùng thread.
//!
//! Dự án này dùng Tokio vì phải đồng thời: hỏi cột bơm, nhận sự kiện định danh, đồng bộ cloud.
//!
//! Hai quy tắc vàng:
//!   1. `async fn` chỉ chạy khi được `.await` (hoặc spawn). Gọi mà không await thì chưa làm gì cả.
//!   2. KHÔNG gọi hàm chặn (thread::sleep, đọc file đồng bộ lâu) trong async. Dùng bản async hoặc
//!      `spawn_blocking`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{interval, sleep, timeout};

/// `async fn` trả về một "future" (việc sẽ hoàn thành sau).
async fn read_status(id: u32) -> u32 {
    print!("đang đọc trạng thái {}", id);
    sleep(Duration::from_millis(20)).await; // chờ mà KHÔNG chặn thread
    println!("đã đọc xong trạng thái {}", id);
    id * 100
}

// `#[tokio::main]` tạo runtime của Tokio rồi chạy hàm main async này.
#[tokio::main]
async fn main() {
    // 1. await: chạy tuần tự.
    let a = read_status(1).await;
    let b = read_status(2).await;
    println!("1. tuần tự: {a}, {b}");

    // 2. join!: chạy ĐỒNG THỜI, chờ cả hai (nhanh gần gấp đôi).
    let (a, b) = tokio::join!(read_status(1), read_status(2));
    println!("2. đồng thời: {a}, {b}");

    // 3. spawn: tạo task chạy nền, `.await` JoinHandle để lấy kết quả. (Giống thread::spawn.)
    let handle = tokio::spawn(async { read_status(3).await });
    println!("3. task trả về {}", handle.await.unwrap());

    // 4. mpsc: gửi nhiều tin từ task này sang task khác.
    let (tx, mut rx) = mpsc::channel::<u32>(8);
    tokio::spawn(async move {
        for i in 1..=3 {
            tx.send(i).await.unwrap();
        }
        // tx bị drop ở đây -> kênh đóng -> vòng while bên dưới tự kết thúc
    });
    let mut got = Vec::new();
    while let Some(v) = rx.recv().await {
        got.push(v);
    }
    println!("4. mpsc nhận {got:?}");

    // 5. select!: chờ NHIỀU việc, việc nào xong trước thì chạy nhánh đó, các việc kia bị huỷ.
    //    Mẫu "hỏi định kỳ cho đến khi có lệnh dừng" dùng trong controller.
    let (cancel_tx, mut cancel_rx) = oneshot::channel::<()>();
    let poller = tokio::spawn(async move {
        let mut ticker = interval(Duration::from_millis(10));
        let mut polls = 0;
        loop {
            tokio::select! {
                _ = ticker.tick() => polls += 1,
                _ = &mut cancel_rx => break,
            }
        }
        polls
    });
    sleep(Duration::from_millis(55)).await;
    cancel_tx.send(()).unwrap(); // oneshot: gửi đúng một lần
    let polls = poller.await.unwrap();
    println!("5. poller đã hỏi {polls} lần (có hỏi: {})", polls > 0);

    // 6. timeout: không chờ quá lâu. Rất quan trọng khi nói chuyện với phần cứng.
    let slow = async {
        sleep(Duration::from_millis(200)).await;
        "xong"
    };
    match timeout(Duration::from_millis(30), slow).await {
        Ok(v) => println!("6. {v}"),
        Err(_) => println!("6. quá thời gian chờ (thiết bị không trả lời)"),
    }

    // 7. watch: kênh "chỉ giữ giá trị mới nhất", hợp để phát trạng thái cho nhiều bên xem.
    let (state_tx, mut state_rx) = watch::channel(String::from("Locked"));
    let watcher = tokio::spawn(async move {
        let mut seen = Vec::new();
        while state_rx.changed().await.is_ok() {
            seen.push(state_rx.borrow_and_update().clone());
        }
        seen
    });
    for s in ["Ready", "Pumping", "Locked"] {
        state_tx.send(s.to_string()).unwrap();
        sleep(Duration::from_millis(10)).await;
    }
    drop(state_tx);
    println!("7. watcher thấy {:?}", watcher.await.unwrap());

    // 8. Hàm chặn thì đẩy sang luồng riêng bằng spawn_blocking.
    let heavy = tokio::task::spawn_blocking(|| {
        std::thread::sleep(Duration::from_millis(50)); // giả lập việc nặng / SDK đồng bộ
        7
    });
    println!("8. spawn_blocking trả về {}", heavy.await.unwrap());

    // 9. Chia sẻ dữ liệu giữa các task: vẫn là Arc<Mutex<T>>.
    //    Dùng std::sync::Mutex nếu KHÔNG giữ khoá qua `.await` (nhanh hơn, đơn giản hơn).
    //    Chỉ dùng tokio::sync::Mutex khi bắt buộc giữ khoá qua `.await`.
    let counter = Arc::new(Mutex::new(0));
    let tasks: Vec<_> = (0..5)
        .map(|_| {
            let counter = Arc::clone(&counter);
            tokio::spawn(async move {
                *counter.lock().unwrap() += 1;
            })
        })
        .collect();
    for t in tasks {
        t.await.unwrap();
    }
    println!("9. counter = {}", *counter.lock().unwrap());

    // BÀI TẬP:
    // 1. Ở mục 2, thử thay `join!` bằng hai `.await` liên tiếp và đo thời gian bằng
    //    `std::time::Instant::now()`.
    // 2. Viết task đếm từ 1 đến 5 mỗi 100ms và dừng sau 350ms bằng `timeout`.
}
