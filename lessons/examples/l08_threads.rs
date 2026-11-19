//! BÀI 8 — Đa luồng (thread): lý thuyết từ con số 0 + cú pháp Rust
//!
//! Chạy:  cargo run -p lessons --example l08_threads
//!
//! Cách đọc: đọc phần lý thuyết (A -> G) bên dưới trước, rồi đọc code từng hàm
//! `spawn_and_join`, `move_closure`... theo đúng thứ tự (mỗi hàm minh hoạ một mục lý thuyết).
//!
//! ════════════════════════════════════════════════════════════════════════════
//! A. LUỒNG (THREAD) LÀ GÌ?
//! ════════════════════════════════════════════════════════════════════════════
//!
//! - TIẾN TRÌNH (process): một chương trình đang chạy (vd: file .exe của bạn).
//!   Hệ điều hành cấp cho nó một vùng RAM riêng, các tiến trình không đọc được RAM của nhau.
//! - LUỒNG (thread): một "dòng thực thi" bên trong tiến trình. Mỗi chương trình luôn có
//!   ít nhất 1 luồng (luồng `main`). Bạn có thể tạo thêm luồng.
//!
//!   Mỗi luồng có RIÊNG:                         Các luồng CHIA SẺ chung:
//!     - stack (biến cục bộ, lời gọi hàm)          - heap (Box, Vec, String...)
//!     - vị trí đang chạy (con trỏ lệnh)           - biến static, code, file đang mở
//!
//!   => Vì chia sẻ heap nên luồng trao đổi dữ liệu rất nhanh, nhưng cũng chính vì thế
//!      mà phát sinh lỗi nguy hiểm (mục B).
//!
//! - Hệ điều hành có một "bộ lập lịch" (scheduler): nó chia thời gian CPU cho các luồng,
//!   chuyển qua lại giữa chúng hàng nghìn lần mỗi giây. Bạn KHÔNG điều khiển được luồng nào
//!   chạy trước, chạy bao lâu => thứ tự chạy giữa các luồng là KHÔNG ĐOÁN TRƯỚC được.
//!
//! - Đồng thời (concurrency) vs song song (parallelism):
//!     + Đồng thời: nhiều việc đang "dang dở" cùng lúc, có thể chỉ 1 nhân CPU luân phiên làm.
//!     + Song song: nhiều việc thật sự chạy cùng một thời điểm trên nhiều nhân CPU.
//!   Luồng cho bạn cả hai (nếu máy nhiều nhân thì chạy song song thật).
//!
//! - Khi nào cần luồng?
//!     1. Việc phải CHỜ (đọc cổng COM, mạng, ổ đĩa): một luồng chờ, các luồng khác vẫn chạy,
//!        giao diện/chương trình không bị đơ. Dự án cây xăng: 1 luồng hỏi bơm, 1 luồng xử lý.
//!     2. Việc TÍNH TOÁN nặng: chia ra nhiều nhân CPU cho nhanh.
//!
//! - Giá phải trả: mỗi luồng tốn RAM cho stack (mặc định của Rust ~2 MB, chỉ là địa chỉ
//!   ảo, dùng đến đâu cấp đến đó) và tốn thời gian tạo (cỡ chục micro-giây). Đừng tạo
//!   hàng chục nghìn luồng; muốn thế thì dùng async (bài 9).
//!
//! ════════════════════════════════════════════════════════════════════════════
//! B. VẤN ĐỀ LỚN NHẤT: DATA RACE (tranh chấp dữ liệu)
//! ════════════════════════════════════════════════════════════════════════════
//!
//! Xét dòng tưởng đơn giản:  `counter += 1`. CPU thực ra làm 3 bước:
//!     (1) ĐỌC counter vào thanh ghi   (2) CỘNG 1   (3) GHI ngược lại vào bộ nhớ
//!
//! Hai luồng cùng chạy, counter đang là 5:
//!     Luồng A: đọc 5            |
//!     Luồng B:                  | đọc 5
//!     Luồng A: cộng -> 6, ghi 6 |
//!     Luồng B:                  | cộng -> 6, ghi 6
//!     Kết quả: 6 (đúng ra phải là 7). Một lần cộng bị MẤT.
//!
//! Data race xảy ra khi đồng thời có đủ 3 điều kiện:
//!     1. Hai luồng trở lên cùng truy cập MỘT vùng nhớ,
//!     2. ít nhất một luồng GHI,
//!     3. không có cơ chế đồng bộ nào chen vào.
//! Hậu quả: kết quả sai, lúc đúng lúc sai (tuỳ may rủi lập lịch), rất khó tái hiện
//! và khó debug. Ở C/C++/Java, compiler không cản bạn. RUST CẢN NGAY LÚC BIÊN DỊCH:
//! code có thể gây data race thì KHÔNG compile được. Đây là "fearless concurrency".
//!
//! (Phân biệt: "race condition" là lỗi logic do phụ thuộc thứ tự chạy, Rust không chặn
//! hết được. "Data race" là truy cập bộ nhớ không đồng bộ, Rust chặn 100% ở safe code.)
//!
//! ════════════════════════════════════════════════════════════════════════════
//! C. RUST LÀM THẾ NÀO ĐỂ CHẶN DATA RACE?
//! ════════════════════════════════════════════════════════════════════════════
//!
//! Dùng chính luật sở hữu (bài 6): tại một thời điểm, một vùng dữ liệu chỉ có
//!     HOẶC nhiều tham chiếu `&T` (chỉ đọc)  HOẶC đúng một `&mut T` (được ghi).
//! Data race cần "nhiều bên + có ghi" => luật này cấm đúng tình huống đó.
//!
//! Áp dụng vào luồng:
//!
//! 1. `thread::spawn` đòi closure phải sống `'static` (xem bài về 'static):
//!    luồng mới có thể sống lâu hơn hàm đã tạo ra nó, nên nó KHÔNG được giữ tham chiếu `&`
//!    tới biến cục bộ (biến đó có thể đã chết khi luồng còn chạy => dangling pointer).
//!    Cách giải: `move` — chuyển QUYỀN SỞ HỮU biến vào closure. Sau `move`, luồng gốc
//!    không dùng được biến đó nữa => không thể cùng truy cập => không race.
//!
//! 2. Muốn nhiều luồng cùng dùng một dữ liệu thì phải CHIA SẺ SỞ HỮU: dùng `Arc<T>`.
//!    - `Rc<T>`  : đếm tham chiếu thường, đếm KHÔNG an toàn khi nhiều luồng => compiler cấm.
//!    - `Arc<T>` : "Atomic Reference Counted", đếm bằng phép nguyên tử => an toàn đa luồng,
//!                 chậm hơn Rc một chút. `Arc::clone(&a)` chỉ tăng bộ đếm, KHÔNG copy dữ liệu.
//!                 Khi bộ đếm về 0 (luồng cuối cùng bỏ nó) thì dữ liệu mới bị drop.
//!    - Nhưng `Arc<T>` chỉ cho đọc (`&T`). Muốn SỬA thì bọc thêm khoá: `Arc<Mutex<T>>`.
//!
//! 3. Hai "trait đánh dấu" (marker trait) mà compiler tự kiểm tra:
//!    - `Send`: giá trị kiểu này được CHUYỂN (move) sang luồng khác an toàn.
//!    - `Sync`: kiểu này được CHIA SẺ tham chiếu `&T` giữa các luồng an toàn.
//!              (T là Sync <=> &T là Send)
//!    Hầu hết kiểu thường (i32, String, Vec, struct gồm các kiểu đó) tự động có cả hai.
//!    Ngoại lệ: `Rc` không Send/Sync; `Cell`/`RefCell` không Sync; con trỏ thô không có.
//!    Bạn hầu như không tự viết `Send`/`Sync`, chỉ đọc lỗi khi compiler báo
//!    "`Rc<..>` cannot be sent between threads safely".
//!
//! ════════════════════════════════════════════════════════════════════════════
//! D. TẠO LUỒNG VÀ CHỜ LUỒNG (`spawn`, `join`)   -> hàm 1, 2
//! ════════════════════════════════════════════════════════════════════════════
//!
//! - `thread::spawn(closure)` tạo luồng mới chạy closure, TRẢ VỀ NGAY `JoinHandle<T>`
//!   (luồng gốc không chờ). `T` là kiểu giá trị closure trả về.
//! - `handle.join()` chặn luồng hiện tại cho đến khi luồng con xong, trả `Result<T, _>`:
//!     Ok(giá trị) nếu luồng chạy xong, Err(..) nếu luồng con bị `panic!`.
//!   Panic trong luồng con CHỈ làm chết luồng đó, không làm chết cả chương trình
//!   (trừ khi bạn `unwrap` kết quả join ở luồng gốc).
//! - QUAN TRỌNG: khi `main` kết thúc, MỌI luồng con bị giết ngay, dù chưa chạy xong.
//!   Vì vậy phải `join` những luồng bạn cần đợi.
//! - Bỏ `JoinHandle` mà không join => luồng "tách rời" (detached), vẫn chạy nhưng bạn
//!   không lấy được kết quả và không biết nó panic hay không.
//!
//! ════════════════════════════════════════════════════════════════════════════
//! E. CÁC CÔNG CỤ CHIA SẺ / GIAO TIẾP GIỮA CÁC LUỒNG
//! ════════════════════════════════════════════════════════════════════════════
//!
//! E1. CHANNEL (mpsc)   -> hàm 3, 8        [ƯU TIÊN SỐ 1]
//!     mpsc = multiple producer, single consumer (nhiều bên gửi, một bên nhận).
//!     Hình dung như ống thư: `tx` (Sender) bỏ thư vào, `rx` (Receiver) lấy thư ra.
//!     - `tx.send(v)` CHUYỂN QUYỀN SỞ HỮU `v` sang bên nhận => gửi xong, bên gửi không
//!       dùng `v` được nữa => không có chuyện hai luồng cùng giữ => hết race.
//!     - `tx.clone()` để có thêm đầu gửi cho luồng khác. `rx` thì KHÔNG clone được.
//!     - `rx.recv()` chờ (block) đến khi có thư; `rx.try_recv()` không chờ;
//!       `for msg in rx` / `rx.iter()` lặp nhận cho đến khi KẾT THÚC.
//!     - Kênh "đóng" khi MỌI `tx` đã bị drop. Lúc đó vòng lặp nhận tự thoát.
//!       => BẪY KINH ĐIỂN: quên `drop(tx)` gốc sau khi đã clone cho các luồng con,
//!       thì vẫn còn một đầu gửi sống, `rx` chờ mãi mãi (treo chương trình). Xem hàm 3.
//!     - Dùng mô hình "actor": mỗi luồng sở hữu dữ liệu của mình, nói chuyện bằng thư.
//!
//! E2. MUTEX (mutual exclusion = loại trừ lẫn nhau)   -> hàm 4
//!     Chia sẻ dữ liệu cần SỬA. Như một phòng chỉ có 1 chìa khoá: ai cầm chìa mới vào.
//!     - `Mutex<T>` bọc dữ liệu `T` BÊN TRONG (khác C/Java: khoá tách rời dữ liệu).
//!       Không có cách nào chạm vào `T` mà không qua khoá => không quên khoá được.
//!     - `m.lock()` chờ đến khi lấy được khoá, trả `Result<MutexGuard<T>, _>`.
//!     - `MutexGuard` hoạt động như `&mut T` (dùng `*guard += 1`), và khi guard bị drop
//!       (ra khỏi phạm vi `}`) thì TỰ MỞ KHOÁ. Không có hàm `unlock()` — đó là cố ý.
//!     - Luồng khác gọi `lock()` khi khoá đang bị giữ sẽ bị CHẶN, nằm chờ.
//!     - "Poisoned" (nhiễm độc): nếu một luồng panic KHI ĐANG GIỮ khoá, dữ liệu có thể ở
//!       trạng thái dở dang, nên Rust đánh dấu khoá là poisoned; `lock()` của luồng sau
//!       trả `Err`. Vì vậy mới có `.lock().unwrap()` (chấp nhận panic dây chuyền).
//!     - Quy tắc vàng: giữ khoá NGẮN nhất có thể. Đừng sleep, đừng I/O, đừng gọi hàm chậm
//!       khi đang giữ khoá — các luồng khác đứng chờ hết.
//!
//! E3. RWLOCK (khoá đọc/ghi)   -> hàm 7
//!     Giống Mutex nhưng tách hai chế độ:
//!       - `read()`  : NHIỀU luồng đọc cùng lúc được.
//!       - `write()` : độc quyền, phải chờ hết người đọc, và chặn người đọc mới.
//!     Hợp cho dữ liệu "đọc nhiều, ghi hiếm" (vd: cấu hình). Nếu ghi thường xuyên hoặc
//!     đoạn đọc rất ngắn thì Mutex đơn giản hơn và thường không chậm hơn.
//!
//! E4. ATOMIC (kiểu nguyên tử)   -> hàm 5
//!     `AtomicBool`, `AtomicU32`... : phép đọc/ghi/cộng là NGUYÊN TỬ — CPU đảm bảo làm
//!     xong trọn vẹn 3 bước (đọc-cộng-ghi) mà không luồng nào chen được. Không cần khoá,
//!     nhanh hơn Mutex. Chỉ dùng cho giá trị đơn giản (cờ, bộ đếm), không bọc được struct.
//!     - `Ordering` (thứ tự bộ nhớ): quy định CPU/compiler được xáo trộn lệnh đến mức nào.
//!         `Relaxed`  : chỉ đảm bảo bản thân phép đó nguyên tử. Đủ cho bộ đếm, cờ dừng độc lập.
//!         `Acquire`/`Release`/`SeqCst`: cần khi dùng atomic để báo hiệu "dữ liệu khác đã sẵn
//!         sàng". Chưa chắc thì dùng `SeqCst` (chặt nhất, an toàn nhất, chậm hơn chút).
//!
//! E5. THREAD::SCOPE   -> hàm 6
//!     Giải quyết hạn chế "phải `'static`" của `spawn`. Trong `thread::scope(|s| {...})`,
//!     mọi luồng tạo bằng `s.spawn` được đảm bảo KẾT THÚC TRƯỚC khi `scope` trả về,
//!     nên chúng được phép MƯỢN `&` / `&mut` biến cục bộ — không cần `move`, không cần `Arc`.
//!     Compiler vẫn kiểm luật: hai luồng không được cùng giữ `&mut` một vùng
//!     (nên ở hàm 6 phải `split_at_mut` chia đôi mảng thành hai đoạn tách biệt).
//!
//! ════════════════════════════════════════════════════════════════════════════
//! F. HAI LỖI CÒN LẠI MÀ RUST KHÔNG CHẶN ĐƯỢC
//! ════════════════════════════════════════════════════════════════════════════
//!
//! - DEADLOCK (khoá chết): luồng A giữ khoá 1 và chờ khoá 2; luồng B giữ khoá 2 và chờ
//!   khoá 1 => cả hai chờ nhau vĩnh viễn, chương trình đứng. Cách tránh:
//!     + luôn khoá nhiều Mutex theo CÙNG MỘT THỨ TỰ ở mọi nơi,
//!     + giữ khoá ngắn, không gọi `lock()` lần hai trên cùng Mutex khi đang giữ nó
//!       (`std::sync::Mutex` không "reentrant": tự khoá chính mình => treo/panic),
//!     + tốt nhất: dùng channel, tránh phải giữ nhiều khoá.
//! - TREO DO CHANNEL: quên đóng đầu gửi (mục E1), hoặc nhận mà không ai gửi.
//! - Cũng lưu ý: `join` mà luồng kia chạy vô hạn => `join` chờ mãi. Cần có cách báo
//!   dừng (cờ atomic ở hàm 5, hoặc gửi tin `Stop` qua channel ở hàm 8).
//!
//! ════════════════════════════════════════════════════════════════════════════
//! G. CHỌN CÔNG CỤ NÀO?
//! ════════════════════════════════════════════════════════════════════════════
//!
//!   - Chuyển dữ liệu một chiều      -> channel (mpsc)      ưu tiên số 1
//!   - Nhiều luồng cùng sửa 1 dữ liệu -> Arc<Mutex<T>>
//!   - Chủ yếu đọc, ít khi sửa        -> Arc<RwLock<T>>
//!   - Cờ bật/tắt, bộ đếm đơn giản    -> Atomic*
//!   - Mượn dữ liệu cục bộ vào luồng  -> thread::scope
//!
//! Sơ đồ quyết định nhanh:
//!   Có cần cả hai luồng cùng truy cập 1 dữ liệu không?
//!     không -> dùng channel (gửi dữ liệu đi, hoặc để luồng sở hữu riêng)
//!     có    -> luồng có sống lâu hơn hàm hiện tại không?
//!                không (làm xong trong hàm) -> thread::scope + mượn trực tiếp
//!                có                         -> Arc<...>
//!                   chỉ là cờ/bộ đếm  -> Arc<Atomic*>
//!                   đọc nhiều ghi ít  -> Arc<RwLock<T>>
//!                   còn lại           -> Arc<Mutex<T>>

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock, mpsc};
use std::thread;
use std::time::Duration;

/// 1. Tạo luồng và chờ kết quả bằng `join`.
fn spawn_and_join() {
    let handle = thread::spawn(|| 40 + 2);
    let value = handle.join().unwrap(); // join trả Result: Err nếu luồng bị panic
    println!("1. luồng trả về {value}");
}

/// 2. `move`: đưa quyền sở hữu biến vào luồng.
fn move_closure() {
    let name = String::from("cột 1");
    let handle = thread::spawn(move || {
        println!("2. luồng dùng '{name}'");
        name.len()
    });
    // println!("{name}"); // LỖI: name đã chuyển vào luồng
    println!("   độ dài {}", handle.join().unwrap());
}

/// 3. Channel: nhiều producer, một consumer.
fn channel_demo() {
    let (tx, rx) = mpsc::channel::<u32>();

    let producers: Vec<_> = (0..3)
        .map(|id| {
            let tx = tx.clone(); // mỗi luồng giữ một đầu gửi
            thread::spawn(move || {
                println!("chạy tỏng thread");
                for i in 0..2 {
                    tx.send(id * 10 + i).unwrap();
                }
            })
        })
        .collect();

    drop(tx); // QUAN TRỌNG: bỏ đầu gửi gốc, nếu không `rx` sẽ chờ mãi
    println!("sau khi drop");
    let mut got: Vec<u32> = rx.iter().collect(); // lặp đến khi mọi đầu gửi đã đóng
    println!("sau khi chạy collect");
    got.sort();
    println!("3. nhận được {got:?}");
    for p in producers {
        println!("chạy trong for");
        p.join().unwrap();
    }
}

/// 4. Arc<Mutex<T>>: chia sẻ và sửa. `Arc` = đếm tham chiếu an toàn giữa các luồng.
fn mutex_demo() {
    let counter = Arc::new(Mutex::new(0u32));
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let counter = Arc::clone(&counter);
            thread::spawn(move || {
                for _ in 0..1000 {
                    // lock() trả MutexGuard: tự mở khoá khi guard ra khỏi phạm vi.
                    *counter.lock().unwrap() += 1;
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    println!("4. tổng = {} (mong đợi 4000)", *counter.lock().unwrap());
}

/// 5. Atomic: cờ dừng luồng nền, không cần Mutex.
fn atomic_stop_flag() {
    let stop = Arc::new(AtomicBool::new(false));
    let ticks = Arc::new(AtomicU32::new(0));

    let worker = {
        let stop = Arc::clone(&stop);
        let ticks = Arc::clone(&ticks);
        thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                ticks.fetch_add(1, Ordering::Relaxed);
                thread::sleep(Duration::from_millis(10));
            }
        })
    };

    thread::sleep(Duration::from_millis(60));
    stop.store(true, Ordering::Relaxed);
    worker.join().unwrap();
    println!(
        "5. luồng nền đã dừng, chạy được nhịp nào đó: {}",
        ticks.load(Ordering::Relaxed) > 0
    );
}

/// 6. `thread::scope`: luồng được phép MƯỢN biến cục bộ vì chắc chắn kết thúc trước khi hàm trả về.
fn scope_demo() {
    let mut readings = vec![1, 2, 3, 4];
    let mid = readings.len() / 2;
    let (left, right) = readings.split_at_mut(mid); // chia làm hai đoạn mượn độc lập

    thread::scope(|s| {
        s.spawn(|| left.iter_mut().for_each(|x| *x *= 10));
        s.spawn(|| right.iter_mut().for_each(|x| *x *= 100));
    });
    println!("6. {readings:?}");
}

/// 7. RwLock: nhiều luồng đọc cùng lúc, ghi thì độc quyền.
fn rwlock_demo() {
    let config = Arc::new(RwLock::new(200u32)); // chu kỳ hỏi (ms)

    let readers: Vec<_> = (0..3)
        .map(|_| {
            let config = Arc::clone(&config);
            thread::spawn(move || *config.read().unwrap())
        })
        .collect();
    let values: Vec<u32> = readers.into_iter().map(|h| h.join().unwrap()).collect();

    *config.write().unwrap() = 500;
    println!(
        "7. các luồng đọc thấy {values:?}, sau khi ghi: {}",
        *config.read().unwrap()
    );
}

/// 8. Mô hình dùng trong dự án: luồng hỏi trạng thái -> channel -> luồng xử lý FSM.
fn pipeline() {
    enum Msg {
        Status(u32),
        Stop,
    }

    let (tx, rx) = mpsc::channel::<Msg>();

    let poller = thread::spawn(move || {
        for ml in [0, 500, 1500, 3000] {
            tx.send(Msg::Status(ml)).unwrap();
            thread::sleep(Duration::from_millis(5));
        }
        tx.send(Msg::Stop).unwrap();
    });

    let fsm = thread::spawn(move || {
        let mut last = 0;
        for msg in rx {
            match msg {
                Msg::Status(ml) => {
                    println!("8.   FSM nhận {ml} ml (thêm {})", ml - last);
                    last = ml;
                }
                Msg::Stop => break,
            }
        }
        last
    });

    poller.join().unwrap();
    println!("8. tổng cuối {} ml", fsm.join().unwrap());
}

fn main() {
    // spawn_and_join();
    // move_closure();
    channel_demo();
    // mutex_demo();
    // atomic_stop_flag();
    // scope_demo();
    // rwlock_demo();
    // pipeline();

    // NHỚ:
    //  - Giữ khoá càng ngắn càng tốt, KHÔNG sleep / làm I/O khi đang giữ khoá.
    //  - Khoá nhiều Mutex thì luôn khoá theo cùng một thứ tự để tránh deadlock.
    //  - `lock().unwrap()`: unwrap vì khoá chỉ lỗi khi luồng khác panic lúc đang giữ ("poisoned").
    //  - Thích channel hơn bộ nhớ chia sẻ: "đừng chia sẻ bộ nhớ để giao tiếp,
    //    hãy giao tiếp để chia sẻ bộ nhớ".

    // BÀI TẬP:
    // 1. Ở `mutex_demo`, thử bỏ `Arc` (dùng `&counter`) và đọc lỗi.
    // 2. Viết luồng nhận lệnh "đọc cột 1/2/3" qua channel và trả kết quả qua channel thứ hai.
}
