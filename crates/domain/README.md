# Tầng: Lõi thuần (domain)

Hàm và máy trạng thái thuần. Không I/O, không đồng hồ, không async. Test bằng `cargo test` trong vài mili giây.

| Crate | Việc | Input | Output |
|---|---|---|---|
| [`station-core`](station-core/README.md) | Kiểu dữ liệu dùng chung và nền tảng lỗi: định danh, đơn vị, Credential, Person, lỗi chung. | Không có: crate này chỉ khai báo kiểu, không nhận dữ liệu từ đâu cả. | `ErrorKind`, `PortError`, `PortResult<T>`: lỗi chung của mọi port. |
| [`montech-codec`](montech-codec/README.md) | Đổi qua lại giữa byte và lệnh/phản hồi Montech RS-485. Thuần, không I/O. | `&[u8]`: khung thô nhận từ đường truyền. | `Vec<u8>`: khung `0x7E | Length | Cmd | Data | CRC | 0x7F`. |
| [`pairing-fsm`](pairing-fsm/README.md) | Máy trạng thái ghép một tài xế và một xe trong cửa sổ thời gian (mặc định 60 giây). Mỗi trụ một bản. | `Event::Identified` (người đã được xác minh, kèm `kind`, thời điểm). | Trạng thái nằm yên: `Idle`, `HaveDriver`, `HaveVehicle` (`Paired`, `Expired` là kết quả dạng Effect, máy tự về `Idle`). |
| [`pump-fsm`](pump-fsm/README.md) | Máy trạng thái một cột bơm: khóa, mở, chờ bóp cò, bơm, khóa lại. Luôn ưu tiên khóa. | `Event::Authorized`. | Trạng thái: `LOCKED`, `ENABLING`, `READY`, `PUMPING`, `LOCKING`, `FAULTED`. |
| [`access-policy`](access-policy/README.md) | Luật hợp lệ: nhận kết quả tra cứu một người và quyết định chấp nhận hay từ chối. | Kết quả tra cứu từ `Directory`: `Person` hoặc `Unknown` hoặc lỗi. | `Verdict::Accept(Person)`. |
| [`sync-fsm`](sync-fsm/README.md) | Máy trạng thái một chu kỳ đồng bộ danh mục (kéo từ cloud, đẩy xuống máy chấm công) cùng chính sách thử lại. | `Event::Tick`. | Trạng thái: `Idle`, `Pulling`, `Pushing`, `Synced`, `Failed`. |
| [`sync-planner`](sync-planner/README.md) | Hàm thuần: đồng bộ xuống máy chấm công MỖI NGƯỜI MỘT THAO TÁC: dấu vân tay trạng thái mong muốn của một người, chuỗi lệnh của một người, và người nào cần đẩy cho máy nào. | `TerminalPerson` (trạng thái mong muốn của một người từ danh mục cục bộ) và dấu vân tay đã đẩy của từng máy. | `person_fingerprint`, `person_steps` (người, xóa hết thẻ, thêm thẻ, mặt), `plan` (người nào cần đẩy cho máy nào). |
| [`topology-planner`](topology-planner/README.md) | Hàm thuần: kiểm tra cấu hình trạm từ server (trụ, cảm biến, máy chấm công) và so khớp với các trụ đang chạy để biết cần bật, dừng hay nối lại gì. | Cấu hình trạm mong muốn (từ DB): danh sách trụ, mỗi trụ có một cảm biến (serial, cổng COM, baud) và một máy chấm công (IP, cổng, tài khoản). | `validate`: `Ok` hoặc danh sách lỗi (từ chối cả bản, không áp nửa vời). |

**Tầng này THUẦN.** `clippy.toml` cấm `Instant::now`, `SystemTime::now`, `sleep`, `std::fs`, `std::net`... và `scripts/check-deps.ps1` quét mã nguồn tìm `async`, `tokio`, `std::fs/net/thread/process`.
