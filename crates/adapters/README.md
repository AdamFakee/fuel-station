# Tầng: Adapter

Nói chuyện với thiết bị và dịch vụ thật, cài các port. Mọi quirk của thiết bị nằm ở đây. Adapter không gọi nhau.

| Crate | Việc | Input | Output |
|---|---|---|---|
| [`adapter-hikvision`](adapter-hikvision/README.md) | Nói chuyện ISAPI với máy chấm công Hikvision: nhận event, phát âm thanh, quản trị người/thẻ/mặt. | Cấu hình máy chấm công (từ server): IP, cổng, https, tên đăng nhập, mật khẩu. | `Credential { cách, mã số, thời điểm, event serial }` cho `IdentitySource`. |
| [`adapter-montech-serial`](adapter-montech-serial/README.md) | Gửi và nhận khung RS-485 với bộ số Montech qua cổng serial. Cài port `PumpDriver`. | `Command` có kiểu từ port `PumpDriver`: `RemoteOn`, `AllowOn`, `SetLimit`, `Read`. | `Reply` có kiểu: `Ack`, `Status`. |
| [`adapter-sqlite`](adapter-sqlite/README.md) | Cài các port lưu trữ bằng SQLite: Directory, SalesStore, AuditLog, OutboxQueue, PartyRepo. | Lời gọi từ các port: `resolve`, `save(sale)`, `append(audit)`, `fetch_due`, `apply(changes)`... | `Person`, `Unknown`, danh sách bản ghi chờ đẩy, hoặc `PortResult` ok/lỗi. |
| [`adapter-cloud-http`](adapter-cloud-http/README.md) | Nói chuyện với cloud: kéo thay đổi danh mục và đẩy outbox. Cài `MasterDataSource` và `CloudSink`. | `pull(since cursor)` từ `MasterDataSource`. | Danh sách `Change` có version (party, credential, ảnh, thu hồi). |

Tầng này được làm I/O. `clippy.toml` ở đây chỉ giữ thiết lập chung.
