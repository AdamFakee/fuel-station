# Cấu trúc dự án và quy trình làm việc

## 1. Cây thư mục

```text
fuel-station/
├── Cargo.toml              Workspace: danh sách crate, version, lint dùng chung, thư viện dùng chung
├── Cargo.lock              Khóa phiên bản thư viện (commit)
├── rust-toolchain.toml     Ghim toolchain "stable" + rustfmt, clippy
├── rustfmt.toml            Định dạng (max_width = 100)
├── clippy.toml             Thiết lập clippy mặc định (lessons, sandbox)
├── .editorconfig  .gitignore  .vscode/
├── README.md               Cổng vào
│
├── crates/                 MÃ CHẠY THẬT, chia 5 tầng. Đọc crates/README.md trước.
│   ├── domain/             Lõi thuần
│   │   ├── station-core/       kiểu chung + nền tảng lỗi/đơn vị/định danh (PumpId, SensorSerial...)   (ĐÃ CÓ CODE)
│   │   ├── montech-codec/      byte <-> lệnh Montech
│   │   ├── pairing-fsm/        ghép tài xế + xe
│   │   ├── pump-fsm/           máy trạng thái cột bơm
│   │   ├── access-policy/      luật hợp lệ
│   │   ├── sync-fsm/           chu kỳ đồng bộ danh mục
│   │   ├── sync-planner/       kế hoạch đẩy xuống máy chấm công
│   │   └── topology-planner/   kiểm tra cấu hình trạm từ server, so khớp với các trụ đang chạy
│   ├── ports/
│   │   └── station-ports/      12 trait (hợp đồng), mỗi port một module
│   ├── adapters/
│   │   ├── adapter-hikvision/        máy chấm công: event, âm thanh, quản trị người/thẻ/mặt
│   │   ├── adapter-montech-serial/   bộ số qua RS-485
│   │   ├── adapter-sqlite/           lưu trữ (kèm migrations/0001_init.sql)
│   │   └── adapter-cloud-http/       cloud: kéo danh mục, đẩy outbox
│   ├── testing/
│   │   └── station-testkit/    fake của mọi port, test hợp đồng, fixtures
│   └── app/
│       └── edge-service/       nối mọi thứ, chạy task nền, tests/flow_1..10
│
├── tools/
│   └── dev-console/        CÔNG CỤ DEV (Tauri): xem và kiểm tra khi phát triển. Workspace riêng, không triển khai
├── lessons/                HỌC Rust: 12 bài chạy được. Không bị luật của dự án.
├── sandbox/                NHÁP và bài tập. Không bị luật của dự án.
├── docs/                   Tài liệu (đánh số theo thứ tự đọc)
├── scripts/                check.ps1, check-deps.ps1, deps-rules.json
└── deploy/                 Đưa lên mini server (chưa làm)
```

Mỗi thư mục có `README.md` nói rõ **Input, Output, Không làm**. Chỉ cần đọc README của thư mục bạn đang làm.

## 2. Một crate gồm những gì

```text
crates/<tầng>/<tên-crate>/
├── Cargo.toml        [lints] workspace = true; chỉ khai báo phụ thuộc được phép
├── README.md         Mục đích, Input, Output, Không làm, Test cần có
├── src/
│   ├── lib.rs        doc `//!` (Input/Output/Không làm), khai báo module, `#[cfg(test)] mod tests;`
│   ├── <module>.rs   mỗi file một trách nhiệm
│   └── tests.rs      unit test (danh sách test cần viết, đang #[ignore])
└── tests/            test tích hợp (chỉ edge-service)
```

## 3. Quy trình thêm tính năng

1. Mở README của crate: đọc Input, Output, Không làm, và checklist "Test cần có".
2. Bỏ `#[ignore]` ở **một** test, viết thân test, thấy nó đỏ.
3. Viết code vừa đủ cho test xanh.
4. Lặp lại. Khi xong, chạy `.\scripts\check.ps1`.
5. Cập nhật tài liệu liên quan nếu đổi hành vi (`docs/02-...` giao thức, `docs/07-...` dữ liệu, `docs/architecture.html` luồng).
6. Commit nhỏ, mỗi commit một ý.

Thứ tự làm đề nghị (từ dưới lên, mỗi bước test được độc lập): `station-core` (đã có) → `montech-codec` → `pump-fsm` →
`access-policy` → `pairing-fsm` → `station-ports` → `station-testkit` → `adapter-sqlite` → `adapter-montech-serial` →
`adapter-hikvision` → `sync-planner`, `sync-fsm`, `topology-planner` → `adapter-cloud-http` → `edge-service`.

## 3b. Triển khai đầu tiên: 3 trụ bơm

Mỗi trụ có một **cảm biến** (bộ số Montech, cổng COM) và một **máy chấm công** (IP tĩnh). **Cấu hình trụ, cảm biến, máy chấm công
lấy từ server** (không file cấu hình cố định, không sửa tại máy cục bộ); cổng COM do người vận hành quy hoạch trên server. Tài xế và xe
**không gắn với trụ**, trụ chỉ ghi lại trong phiên để thống kê. Chi tiết: `docs/07-local-data.md` mục 2.4; hoạt ảnh: luồng 9 và 10 trong
`docs/architecture.html`. Cấu hình cục bộ chỉ còn: địa chỉ server, mã trạm, token, thư mục dữ liệu.

## 3c. Công cụ dev (Tauri)

`tools/dev-console/` là cửa sổ desktop để **xem và kiểm tra** khi dev: trạng thái FSM từng trụ, Event/Effect, khung RS-485, dữ liệu;
chế độ giả lập có thể bơm credential giả và tua thời gian. Ảnh hưởng tới phần còn lại được giữ ở mức tối thiểu:

| Chỗ | Cách |
|---|---|
| Không làm chậm `cargo test`, `clippy`, `check.ps1` | workspace riêng (`exclude` ở `Cargo.toml` gốc), `Cargo.lock` và `target/` riêng |
| Không đụng kiến trúc | chỉ là client quan sát; `crates/` không được phụ thuộc vào nó |
| Cần gửi kiểu của lõi sang giao diện | feature `serde` **tùy chọn** ở `station-core` (mặc định tắt) |
| Cần quan sát `edge-service` thật | feature `debug` (mặc định tắt) với module `debug_bus` |
| Không có Tauri trong bản triển khai | công cụ dev không bao giờ được cài lên mini server; service chạy nền, không màn hình |

## 4. Câu hỏi thiết kế đang mở (bạn quyết khi tới đó)

| # | Câu hỏi | Ảnh hưởng | Ở đâu |
|---|---|---|---|
| 1 | `Event` và `Effect` dùng **một enum chung** ở `station-core`, hay **mỗi FSM tự định nghĩa** rồi `edge-service` ánh xạ? | Chung: main đơn giản nhưng các FSM bị gắn với nhau. Riêng: tách bạch hơn nhưng phải viết bước ánh xạ | `station-core/README.md` |
|   | **ĐÃ CHỌN: mỗi FSM tự định nghĩa**, `edge-service` ánh xạ ở `mapping.rs` (`pump-fsm` và `PumpDriver` có kiểu riêng, đổi qua lại một chỗ). | Các FSM không gắn với nhau; chi phí là một file ánh xạ nhỏ, có test qua các luồng | `edge-service/src/mapping.rs` |
| 2 | Port là **đồng bộ** hay **`async fn`**? | Ảnh hưởng mọi adapter và `edge-service`; nếu async thì phải cho phép thư viện đi kèm trong `deps-rules.json` | `station-ports/README.md` |
|   | **ĐÃ CHỌN: đồng bộ** (`fn`), `edge-service` dùng thread và channel: mỗi trụ một thread; test chạy chế độ inline không thread nên xác định. Lý do: quy mô 3 trụ, các adapter (cổng COM, `ureq`, SQLite) vốn là chặn (blocking), và test đơn giản hơn nhiều. Cần `async` thì sửa chữ ký port, logic giữ nguyên. | Không cần tokio ở lõi; tầng app vẫn có thể thêm tokio sau | `edge-service/README.md` |
| 3 | Người cùng loại tới lần hai trong `pairing-fsm`: thay thế, bỏ qua, hay báo lỗi? | hành vi ghép cặp | `pairing-fsm/README.md` |
| 4 | `WrongKind` trong `access-policy` còn cần không? | DB đã chặn xe có mặt/vân tay | `access-policy/README.md` |
| 5 | Chọn thư viện log (đề xuất `tracing`) | chỉ dùng ở adapters, app | `docs/08-conventions.md` |
|   | **ĐÃ CHỌN tạm: crate `log`** (facade, không ép runtime); `main` có bộ ghi stderr tối giản. Đổi sang `tracing` sau thì chỉ sửa `main` và các lời gọi `log::...` | Lõi không ghi log | `edge-service/src/main.rs` |
| 6 | Các điểm cần chốt về dữ liệu và đồng bộ | xem mục 8 của `docs/07-local-data.md` | `docs/07-local-data.md` |

## 5. Quản lý phiên bản và git

- Nhánh: `main` luôn xanh (`check.ps1` qua). Làm việc trên nhánh `feat/...`, `fix/...`.
- Không commit `target/`. Commit `Cargo.lock` (đây là chương trình, không phải thư viện).
- `tools/console/` (demo Python cũ) bị loại khỏi git; không phụ thuộc vào nó.

## 6. Triển khai

Xem `deploy/README.md` (chưa làm). Nguyên tắc: cấu hình tách khỏi file chạy, dữ liệu tách khỏi file chạy, một lệnh để quay lại bản cũ.
