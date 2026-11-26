# station-core

Kiểu dữ liệu dùng chung và nền tảng lỗi: định danh, đơn vị, Credential, Person, lỗi chung.

**Tầng:** Lõi thuần (domain)  ·  **Thư mục:** `crates/domain/station-core`

## Input

- Không có: crate này chỉ khai báo kiểu, không nhận dữ liệu từ đâu cả.

## Output

- `ErrorKind`, `PortError`, `PortResult<T>`: lỗi chung của mọi port.
- Đơn vị: `Ml` (mililít), `TimeMs` (mốc thời gian), `DurationMs` (khoảng thời gian).
- Định danh: `PumpId` (trụ), `SensorSerial` (serial cảm biến/bộ số), `TerminalId`, `PartyId`, `CredentialId`, `SessionId`.
- Đối tượng và xác thực: `PartyKind`, `Method`, `PartyStatus`, `CredentialStatus`, `Person`, `Resolved` (kết quả tra cứu), `IdentifiedParty`, `RejectReason`.
- Đồng bộ xuống máy chấm công: `TerminalPerson`, `TerminalFace` (trạng thái mong muốn của một người trên máy).

## Không làm

- Có logic nghiệp vụ hay máy trạng thái.
- Làm I/O hoặc đọc đồng hồ.
- Phụ thuộc crate nào khác trong workspace.

## Phụ thuộc

- Crate trong workspace được phép: không có
- Thư viện ngoài: chỉ `thiserror`, `serde`. Thêm cái khác phải sửa `scripts/deps-rules.json` (cố ý, để phải cân nhắc).
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Cấu trúc `src/`

| Module | Việc |
|---|---|
| `error` | Lỗi nền tảng: `ErrorKind`, `PortError`, `PortResult`. |
| `units` | Đơn vị có kiểu: `Ml`, `TimeMs`, `DurationMs`. |
| `ids` | Định danh có kiểu: `PumpId`, `SensorSerial`, `TerminalId`, `PartyId`, `CredentialId`, `SessionId`. |
| `terminal_person` | Trạng thái mong muốn của một người trên máy chấm công: `TerminalPerson`, `TerminalFace`. |

## Nền tảng đã có sẵn (để bạn dùng ngay)

| Thứ | Dùng khi |
|---|---|
| `ErrorKind` | phân loại lỗi để lõi quyết định (`is_retryable()`), không đọc chuỗi lỗi |
| `PortError` | lỗi chung trả ra từ MỌI hàm của port. Tạo bằng `PortError::timeout("...")`, gắn lỗi gốc bằng `.with_source(e)` |
| `PortResult<T>` | `Result<T, PortError>` |
| `Ml`, `TimeMs`, `DurationMs` | mọi giá trị có đơn vị. Không dùng `u64` trần |
| `PumpId`, `SensorSerial`, `PartyId`, `CredentialId`, `SessionId`, `TerminalId` | mọi định danh. Không dùng số trần. `PumpId` là trụ (ổn định), `SensorSerial` là serial bộ số (đổi khi thay cảm biến) |

Quy ước lỗi (đầy đủ ở `docs/08-conventions.md`):

- **Mỗi crate có enum lỗi riêng** bằng `thiserror` cho lỗi của chính nó (ví dụ `FrameError` trong `montech-codec`).
- **Ranh giới port** thì đổi sang `PortError` (kèm `.with_source(...)`). Lõi chỉ thấy `PortError`.
- **Lõi không panic**: không `unwrap()`, `expect()`, `panic!` (lint cảnh báo). Dùng `Result` hoặc `Option`.

## Ghi chú

- **Câu hỏi mở:** `Event` và `Effect` đặt chung ở đây (một enum cho mọi FSM) hay mỗi FSM tự định nghĩa rồi `edge-service` ánh xạ? Xem `docs/05-project-structure.md`.
