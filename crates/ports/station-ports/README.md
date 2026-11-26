# station-ports

Các hợp đồng (trait) giữa lõi và thế giới ngoài. Chỉ khai báo, không có cài đặt.

**Tầng:** Port (trait)  ·  **Thư mục:** `crates/ports/station-ports`

## Input

- Không có.

## Output

- 12 port, mỗi port một thư mục gồm `mod.rs` và `tests.rs`: xem bảng bên dưới.

## Không làm

- Có cài đặt (đó là việc của adapter). Bản giả chỉ nằm trong `tests.rs` của từng port, để kiểm hợp đồng.
- Phụ thuộc adapter hay FSM (nên `PumpDriver` có kiểu lệnh riêng, không dùng của `pump-fsm`; `edge-service` đổi qua lại).
- Có logic nghiệp vụ.

## Phụ thuộc

- Crate trong workspace được phép: `station-core`
- Thư viện ngoài: chỉ `thiserror`, `serde`. Thêm cái khác phải sửa `scripts/deps-rules.json` (cố ý, để phải cân nhắc).
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Cấu trúc `src/`

Mỗi port là một thư mục `<port>/` gồm `mod.rs` (trait và kiểu đi kèm) và `tests.rs` (bản giả và test) cạnh nhau. Dùng `mod.rs` là ngoại lệ có chủ ý của riêng crate này (`lib.rs` có `allow(clippy::mod_module_files)` kèm lý do); các crate khác vẫn dùng `foo.rs` + `foo/`.

```
src/
├── lib.rs
├── directory/
│   ├── mod.rs
│   └── tests.rs
├── identity_source/
│   ├── mod.rs
│   └── tests.rs
└── ...                     (12 port, cùng khuôn)
```

| Port | Việc | Cách gọi | Test |
|---|---|---|---|
| `Directory` | tra `Credential` -> `Resolved`; không có thì `Ok(None)` (không phải lỗi) | `&self` | 3 |
| `IdentitySource` | luồng `IdentityEvent` (credential, giờ nhận, dấu vết máy). KHÔNG báo vai trò | `&mut self` (một task sở hữu) | 2 |
| `PumpDriver` | gửi `DriverCommand`, nhận `DriverReply` có kiểu; một bản mỗi trụ | `&mut self` | 3 |
| `Announcer` | phát `Prompt` tại trụ. Lỗi chỉ ghi log | `&self` | 2 |
| `Clock` | `now() -> TimeMs` | `&self` | 1 |
| `SalesStore` | mở và đổi trạng thái phiên; lưu giao dịch **cùng** ghi outbox trong một giao dịch | `&self` | 4 |
| `AuditLog` | thêm dòng `auth_log`, loại trùng theo (máy, số thứ tự sự kiện) | `&self` | 3 |
| `OutboxQueue` | lấy dòng đến hạn, đánh dấu đã gửi hoặc lỗi (`Failure`), gửi lại dòng `dead` | `&self` | 5 |
| `CloudSink` | gửi `Envelope` đi; lỗi tạm thời thử lại, `Rejected` thì thôi | `&self` | 2 |
| `MasterDataSource` | kéo `PullBatch` (thay đổi danh mục và cấu hình trạm) kể từ `Cursor` | `&self` | 4 |
| `PartyRepo` | áp lô thay đổi trong một giao dịch, cursor, đọc cấu hình trạm, dòng đồng bộ xuống máy (mỗi dòng một người), trạng thái mong muốn của người | `&self` | 5 |
| `TerminalAdmin` | thực hiện `TerminalCommand` (upsert hoặc xóa người, thẻ, mặt) trên một máy | `&self` | 5 |

Tổng 39 test, đều đạt (`cargo test -p station-ports`).

## Quy ước chung

- Mọi hàm trả `PortResult<T>` (từ `station-core`). Lõi quyết định thử lại hay không dựa vào `ErrorKind` (`Timeout`, `Unavailable` thử lại được;
  `Rejected`, `InvalidData`, `Conflict` thì không), **không** đọc chuỗi lỗi.
- **"Không có" không phải lỗi:** `Directory` trả `Ok(None)`; lưu trùng của `SalesStore` và `AuditLog` trả `Duplicate`. Lỗi là khi không làm được việc.
- **Fail closed:** `Directory` lỗi thì người gọi từ chối, không coi như "không có".
- **Cách gọi:** trait chia sẻ giữa các task dùng `&self` và `Send + Sync`; trait giữ một kết nối hay luồng (`IdentitySource`, `PumpDriver`) dùng
  `&mut self` và `Send`, do đúng một task sở hữu.
- **Bí mật:** mật khẩu máy chấm công là `Secret` (ở `station-core`), `Debug` luôn in `Secret(***)`.

## Ghi chú

- **Đồng bộ (`fn`), đã chốt** (xem `docs/05-project-structure.md` mục 4): `edge-service` chạy bằng thread. Đổi sang `async fn` thì chỉ sửa chữ ký, logic hợp đồng giữ nguyên,
  nhưng phải cho phép thư viện đi kèm trong `scripts/deps-rules.json`.
- **Kiểu của port tách khỏi kiểu của FSM:** `DriverCommand`, `Prompt`... có hình dạng giống `PumpCommand`, `PromptKind` của `pump-fsm`
  theo ý đồ, vì port không được phụ thuộc domain. Nếu thấy trùng lặp phiền thì có thể đưa các enum dùng chung vào `station-core`.
- **`SalesStore` có thêm `open_session` và `set_session_state`** so với README cũ: phiên đổ cần được lưu và có mã (`SessionId`) trước khi có giao dịch.
- **Lô và cursor:** `PartyRepo::apply` chỉ dời cursor sau khi áp cả lô; bản ghi có `version` cũ hơn hoặc bằng bị bỏ qua (áp lại không hại).
- **Chưa có vân tay** ở `TerminalCommand` và trạng thái mong muốn `TerminalPerson` (cách đẩy mẫu vân tay qua ISAPI chưa kiểm chứng).
