# adapter-sqlite

Cài các port lưu trữ bằng SQLite: Directory, SalesStore, AuditLog, OutboxQueue, PartyRepo.

**Tầng:** Adapter  ·  **Thư mục:** `crates/adapters/adapter-sqlite`

## Input

- Lời gọi từ các port: `resolve`, `save_sale`, `append`, `due`, `apply`...

## Output

- `Resolved`, `Ok(None)`, danh sách bản ghi chờ đẩy, hoặc `PortResult` ok/lỗi.

## Không làm

- Chứa luật nghiệp vụ (luật ở `access-policy`).
- Gọi adapter khác.
- Quyết định khi nào ghi (việc của `edge-service`).
- Đọc đồng hồ (mọi mốc thời gian là tham số).

## Phụ thuộc

- Crate trong workspace được phép: `station-core`, `station-ports`
- Dev-dependency: `station-testkit`
- Thư viện ngoài: `rusqlite` (bản `bundled`, tự biên dịch SQLite nên máy triển khai không cần cài SQLite), `serde_json` (payload outbox).
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Cấu trúc `src/`

| Module | Việc |
|---|---|
| `lib.rs` | `SqliteStore`: một đối tượng cài mọi port. Mở file hoặc `:memory:`, bật khóa ngoại và WAL, áp migration. Một kết nối sau `Mutex`. |
| `migrations` | Chạy `migrations/*.sql` theo `PRAGMA user_version`, mỗi file một giao dịch. |
| `error` | Đổi lỗi SQLite sang `PortError`: vi phạm ràng buộc hoặc trigger là `Conflict`, DB bận là `Unavailable`. |
| `convert` | Đổi kiểu lõi và cột SQLite (thời gian, số, tên enum). |
| `directory` | `Directory` (chỉ đọc). |
| `sales_store` | `SalesStore`: phiên đổ, giao dịch bơm, outbox, trong MỘT giao dịch. |
| `audit_log` | `AuditLog`: chỉ thêm, loại trùng theo (máy, số thứ tự sự kiện). |
| `outbox_queue` | `OutboxQueue`: lấy dòng đến hạn, lùi lịch, `dead`, gửi lại. |
| `party_repo` | `PartyRepo`: áp lô thay đổi, cursor, cấu hình trạm, dòng đồng bộ xuống máy, dựng lệnh. |

## Migration

- `migrations/0001_init.sql`: schema chính (chép từ `docs/07-local-data.md`).
- `migrations/0002_face_image.sql`: bảng `face_image` (ảnh mặt do server cấp: URL hoặc dữ liệu), vì schema đầu chưa có chỗ lưu.

## Luật quan trọng của từng port

- **Directory:** credential đã thu hồi hoặc người bị cấm vẫn được trả về (để luật từ chối đúng lý do); mã số cấp lại thì trả bản đang hiệu lực; giờ DB (giây) đổi sang mili giây.
- **SalesStore:** `save_sale` ghi sale, chuyển phiên sang `completed` và ghi outbox `sale.completed` cùng một giao dịch; lỗi thì không có gì được ghi. Phiên phải ở `pumping`
  (trigger chỉ cho `pumping -> completed`). Cùng (serial bộ số, số thứ tự) lưu lần hai trả `Duplicate`. Giao dịch phải có `finished_at` hoặc `started_at` để có giờ
  đóng phiên (adapter không đọc đồng hồ). Đóng phiên không bơm (`timed_out`, `enable_failed`, `cancelled`) ghi outbox `session.closed`.
- **AuditLog:** chỉ thêm (trigger chặn `UPDATE`); cùng sự kiện của máy chỉ ghi một lần (`ON CONFLICT DO NOTHING`, chỉ bỏ qua lỗi trùng, các ràng buộc khác vẫn báo lỗi).
- **OutboxQueue:** lấy dòng `pending` đã đến hạn theo `id`; dòng lùi lịch không chặn dòng sau; `sent` là trạng thái cuối, nội dung bất biến (trigger).
- **PartyRepo:**
  - `apply` là một giao dịch: ghi danh mục, đặt dòng `terminal_sync` về `pending`, dời cursor; lỗi thì không ghi gì và cursor không dời.
  - Chỉ áp bản có `version` lớn hơn; `version` từ server phải từ 1 (0 nghĩa là "chưa từng đẩy").
  - Hành động đồng bộ suy ra từ trạng thái: người `active` thì `Upsert`, `blocked` hoặc `inactive` thì `Delete`; credential `Upsert` chỉ khi **cả credential lẫn chủ của nó** còn hoạt động,
    ngược lại là `Delete` (máy đòi có người trước rồi mới nhận thẻ và mặt, nên không đẩy thẻ của người không được đẩy).
  - Máy chấm công mới nhận TOÀN BỘ danh mục hiện có.
  - Người phải đứng trước credential của họ trong lô.
  - `command_for` dựng `TerminalCommand` từ dòng đồng bộ (mặt chưa có ảnh thì `Ok(None)`).
  - Đường chuyển trạng thái `terminal_sync` đi đúng trigger: `failed -> pending -> synced`, `pending -> failed -> dead`.

## Test (56 test đạt, 1 còn `#[ignore]`)

`src/tests.rs` (chung: migration, ràng buộc schema, Directory, AuditLog, OutboxQueue) cùng hai file riêng cho dễ theo dõi:

- `src/tests/sales_store.rs` (11 test): phiên, chuyển trạng thái, giờ và lịch sử, giao dịch nguyên tử, trùng, một giao dịch mỗi phiên, outbox.
- `src/tests/party_repo.rs` (25 test): áp lô và cursor, bản cũ, hoàn tác khi lỗi, hành động xóa (kể cả thẻ của người bị cấm), máy mới, trạng thái đồng bộ, dựng lệnh, cấu hình trạm, ràng buộc trụ.

Còn `#[ignore]`: `passes_directory_contract_suite` (chờ `station-testkit` có bộ test hợp đồng).

## Ghi chú

- Dùng SQLite trong bộ nhớ (`:memory:`) để test nhanh, không cần phần cứng.
- Một kết nối sau `Mutex` là đủ cho vài trụ và đơn giản; cần đọc song song nhiều thì đổi sang pool sau.
- Vân tay chưa đồng bộ xuống máy (cách đẩy qua ISAPI chưa kiểm chứng): credential `fingerprint` được lưu nhưng không sinh dòng `terminal_sync`.
- Mật khẩu máy chấm công lưu nguyên văn ở `terminal.password` (server gửi kèm, mạng LAN), trong code luôn là `Secret` và view `station_config` không có cột mật khẩu.
