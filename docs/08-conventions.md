# Quy ước viết code và lint

Mọi quy ước ở đây đều được **máy ép** (rustc, clippy, hoặc `scripts/check-deps.ps1`) trừ những mục có ghi "thủ công".
Chạy tất cả bằng một lệnh: `.\scripts\check.ps1` (ranh giới crate, fmt, clippy với `-D warnings`, test).

Áp dụng cho các crate trong `crates/`. `lessons/` và `sandbox/` là chỗ học nên **không bị** các luật này.

## 1. Tương quan với TypeScript (để biết cái nào ép bằng gì)

| Bên TypeScript | Bên Rust của dự án | Ép bằng |
|---|---|---|
| `no-restricted-imports`, `eslint-plugin-boundaries` (tầng A không được import tầng B) | **Khai báo `[dependencies]` trong `Cargo.toml`** + luật ở `scripts/deps-rules.json` | `scripts/check-deps.ps1` |
| Import từ thư viện chưa cài thì lỗi | Crate chưa khai báo trong `Cargo.toml` thì `use` báo lỗi biên dịch | rustc |
| `no-unused-vars`, `no-unused-imports` | `unused_imports` | rustc (cảnh báo, `-D warnings` thành lỗi) |
| `import/no-namespace`, cấm `import * as` | `clippy::wildcard_imports`, `clippy::enum_glob_use` | clippy |
| `no-restricted-syntax` (cấm `Date.now()`, `fs` ở chỗ nào đó) | `disallowed-methods`, `disallowed-types` trong `clippy.toml` của từng tầng | clippy |
| `no-console` | `clippy::print_stdout`, `print_stderr`, `dbg_macro` | clippy |
| `no-non-null-assertion` (`!`), `no-explicit-any` | `clippy::unwrap_used`, `expect_used`, `panic`, `indexing_slicing` | clippy |
| `eslint-disable` phải có mô tả | `#[allow(..., reason = "...")]`, thiếu lý do thì lỗi (`allow_attributes_without_reason`) | clippy |
| Không export thứ nội bộ (`internal`) | `pub(crate)` + `unreachable_pub` | rustc |
| `index.ts` gom export | `lib.rs` với `pub use` | thủ công |
| `import/order` | xem mục 3 (thủ công) | **không ép được trên bản ổn định**, xem mục 3 |

## 2. Cấu trúc crate và file

- Crate đặt tên kebab-case (`pairing-fsm`), file và module đặt snake_case (`pairing_fsm.rs`).
- Mỗi crate: `README.md` (Input, Output, Không làm), `src/lib.rs` mở đầu bằng doc `//!`, `src/tests.rs`. Xem `crates/README.md`.
- **Không dùng `mod.rs`.** Viết `foo.rs` kèm thư mục `foo/` (lint `mod_module_files` báo lỗi).
- `lib.rs` chỉ khai báo module và `pub use`. Module mặc định **private** (`mod x;`); chỉ `pub mod` khi cố ý (ví dụ `station-ports`, `station-testkit`).
- Item chỉ dùng trong crate thì `pub(crate)`, không `pub` (lint `unreachable_pub`).
- Mỗi file một trách nhiệm. File vượt khoảng 400 dòng hoặc có hai trách nhiệm thì tách module con.
- Mọi item `pub` có doc `///` (lint `missing_docs`).

## 3. Import

Thứ tự trong một file, **cách nhau một dòng trống**:

```rust
use std::collections::HashMap;          // 1. thư viện chuẩn (std, core, alloc)

use thiserror::Error;                   // 2. thư viện ngoài

use station_core::{PartyId, TimeMs};    // 3. crate khác trong workspace

use crate::ids::Local;                  // 4. của chính crate (crate::, super::, self::)
```

- Trong mỗi nhóm sắp theo bảng chữ cái (`cargo fmt` tự làm).
- **Không `use x::*`** (lint báo lỗi). Ngoại lệ duy nhất: `use super::*;` trong module `#[cfg(test)]`.
- **Không `use Enum::*`** (lint `enum_glob_use`). Viết `Method::Face`.
- Dùng đường dẫn `crate::...` thay vì chuỗi `super::super::...`.
- Không đặt `use` ở giữa hàm, trừ khi để giới hạn phạm vi có chủ đích.

> **Thủ công:** thứ tự nhóm (std, ngoài, workspace, crate) **không ép được** bằng công cụ ổn định. `rustfmt` chỉ có
> `group_imports` và `imports_granularity` ở bản **nightly**, mà dự án ghim toolchain `stable`. Xem `rustfmt.toml`.
> Giữ thứ tự bằng review. Nếu muốn ép, đổi sang nightly chỉ để chạy `cargo +nightly fmt`.

## 4. Ranh giới giữa các crate (phần quan trọng nhất)

Đọc `crates/README.md` để biết ai được phụ thuộc ai. Tóm tắt: `domain` chỉ phụ thuộc `station-core`; `ports` chỉ phụ thuộc
`station-core`; `adapters` phụ thuộc `station-core` và `station-ports`, **không phụ thuộc adapter khác**; `app` nối tất cả.

Muốn thêm một phụ thuộc mà luật chưa cho phép thì script sẽ báo. **Đừng sửa luật cho qua.** Hãy hỏi trước: có phải thứ này
thuộc về tầng khác không? Chỉ sửa `scripts/deps-rules.json` khi đã cân nhắc, và ghi lý do ở commit.

Tầng **thuần** (`domain`, `ports`) còn bị cấm những thứ sau (clippy cấm trong `clippy.toml`, script quét mã nguồn):

| Cấm | Dùng thay |
|---|---|
| `Instant::now()`, `SystemTime::now()` | nhận `TimeMs` qua tham số, hoặc port `Clock` |
| `thread::sleep` | thời gian là `Event::Tick` |
| `std::fs`, `std::net`, `std::process`, `std::env::var` | port |
| `async`, `.await`, `tokio` | hàm thuần, đồng bộ |
| `println!`, `dbg!` | không in; trả giá trị hoặc `Effect` |

## 5. Tên gọi và kiểu

- Hàm, biến, module: `snake_case`. Kiểu, trait, enum: `PascalCase`. Hằng: `SCREAMING_SNAKE_CASE`.
- **Đơn vị nằm trong tên hoặc trong kiểu:** `limit_ml`, `ready_timeout_ms`, hoặc tốt hơn là kiểu `Ml`, `TimeMs`, `DurationMs`.
  Không dùng `u64` trần cho thứ có đơn vị.
- **Định danh có kiểu:** `PumpId`, `SensorSerial`, `PartyId`... không truyền số trần (tránh nhầm mã trụ với serial cảm biến, hay với mã người).
- Không "số ma": `const LOST_AFTER_MISSES: u32 = 3;` kèm comment lý do.
- Trạng thái và sự kiện là **enum**, không dùng chuỗi hoặc số.
- Tiền và lít dùng số nguyên RAW như bộ số trả, không dùng số thực.

## 6. Lỗi và `Result`

- **Mỗi crate có enum lỗi riêng** bằng `thiserror` cho lỗi của chính nó (ví dụ `FrameError`).
- **Ranh giới port** thì trả `PortResult<T>` (`Result<T, PortError>`) từ `station-core`. Adapter đổi lỗi nội bộ sang `PortError`
  và gắn lỗi gốc bằng `.with_source(e)`.
- **Lõi quyết định bằng `ErrorKind`**, không đọc chuỗi lỗi. Chỉ `Timeout` và `Unavailable` mới thử lại (`is_retryable()`).
- **Không panic trong code chạy thật:** cấm `unwrap()`, `expect()`, `panic!`, `todo!`, `unimplemented!`, và chỉ mục `buf[i]`
  (dùng `.get(i)`). Trong test thì được phép. Với điều bất biến thật sự cần `expect`:

  ```rust
  #[allow(clippy::expect_used, reason = "hằng số này được kiểm ở test, không thể None")]
  ```
- Lỗi của thứ phụ (phát thông báo, ghi log) **không được** làm hỏng vòng điều khiển cột bơm: ghi log rồi đi tiếp.

## 7. Thời gian

Lõi không đọc đồng hồ. Thời gian đi vào qua tham số (`TimeMs`) hoặc `Event::Tick`. Chỉ `edge-service` có `SystemClock`.
Nhờ vậy test mốc 20 giây, 60 giây chạy tức thì với `ManualClock`.

## 8. Máy trạng thái (FSM)

- Dạng hàm thuần: `(State, Event) -> (State, Vec<Effect>)`. FSM chỉ **trả về Effect**, không tự gọi I/O.
- `match` trên trạng thái và sự kiện **phải liệt kê hết**, không dùng `_ =>`. Thêm biến thể mới thì trình biên dịch chỉ
  ra mọi chỗ phải sửa. Hai lint `wildcard_enum_match_arm` và `match_wildcard_for_single_variants` ép điều này ở tầng `domain`.
- Trạng thái cuối (`completed`, `timed_out`...) không có đường đi ra.

## 9. Comment và tài liệu

- Giải thích **vì sao**, không chép lại **cái gì**. Tiếng Việt được.
- Doc `///` cho mọi item `pub`; ghi rõ input, output, khi nào lỗi.
- Đổi hiểu biết về giao thức hoặc kiến trúc thì cập nhật tài liệu liên quan trong cùng commit.

### Viết tài liệu hướng dẫn: theo style của `docs/huong-dan-trien-khai.html`

Mọi tài liệu mới viết cho người đọc (hướng dẫn cài đặt, vận hành, quy trình, giải thích luồng) **lấy file
[`huong-dan-trien-khai.html`](huong-dan-trien-khai.html) làm mẫu**. Tài liệu `.md` cũ giữ nguyên; khi viết lại hoặc mở rộng đáng kể thì chuyển sang style này.

**Hình thức**
- Một file HTML độc lập trong `docs/`, không phụ thuộc thư viện hay font ngoài (mở được khi không có mạng, in được).
- Bảng màu và bố cục lấy từ trang admin: thanh bên xanh `#1f4e79` có mục lục (làm nổi mục đang đọc), nền `#f6f8f9`,
  thẻ trắng viền `#e2e8f0` bo góc, chữ Inter hoặc font hệ thống. Chỉ giao diện sáng. Dùng đúng các biến màu `:root` của file mẫu,
  không tự chế màu mới.
- Nhãn trạng thái dùng lại `badge` (ok, warn, bad, info, off), hộp lưu ý dùng `note` (info, warn, bad, ok), lệnh nằm trong
  khối `cmd` có nút **Sao chép**, bảng dùng `tw` (tiêu đề chữ hoa, nền xám nhạt).
- Nội dung phụ thuộc hệ điều hành thì dùng nút chọn Windows/Linux dùng chung cả trang (`win-only`, `lin-only`), không viết hai bản.
- Chạy được trên điện thoại (thanh bên thu lại) và có kiểu in (`@media print`).

**Cách viết**
- Tiếng Việt, câu ngắn, giữ nguyên thuật ngữ kỹ thuật tiếng Anh (token, service, schema...).
- Sắp theo hành trình người đọc: tổng quan có sơ đồ → chuẩn bị (danh sách có ô tick) → các bước đánh số → kiểm tra đã xong chưa →
  vận hành (đổi, cập nhật, quay lại, gỡ) → xử lý sự cố (bảng triệu chứng, nguyên nhân, cách xử) → phụ lục tra cứu (đường dẫn, lệnh nhanh, phân quyền).
- Mỗi bước nói rõ **làm gì, ra kết quả gì, sai thì thấy gì**. Việc nguy hiểm (mất dữ liệu, khóa chỉ hiện một lần, xóa) đặt trong hộp `note bad` hoặc `warn`.
- Lệnh và đường dẫn phải **đúng với script và code đang có**: chạy thử hoặc đối chiếu trước khi ghi. Cái gì chưa kiểm chứng trên máy thật thì ghi rõ là chưa.
- Không đưa mật khẩu, khóa, token thật vào tài liệu; dùng chỗ trống như `<khóa API>`.
- Đổi script hoặc hành vi thì sửa tài liệu trong cùng commit (như quy tắc ở trên).

## 10. Thêm thư viện

1. Khai báo version ở `[workspace.dependencies]` của `Cargo.toml` gốc, crate con dùng `ten.workspace = true`.
2. Tầng `domain` và `ports` chỉ cho `thiserror`, `serde`. Thư viện khác (ví dụ `tokio`) **không vào được** lõi. Nếu thật sự cần
   thì sửa `scripts/deps-rules.json` có chủ đích.
3. Thư viện cho adapter (`rusqlite`, `serialport`, `reqwest`...) thêm vào đúng crate adapter đó.
4. Chưa chọn thư viện log; khi chọn (đề xuất `tracing`) thì chỉ dùng ở `adapters` và `app`.

## 11. Danh sách lint và ai ép

| Lint | Mức | Ở đâu |
|---|---|---|
| `unsafe_code` | forbid | workspace |
| `missing_docs`, `unreachable_pub`, `rust_2018_idioms` | warn | workspace |
| `clippy::all` | warn | workspace |
| `unwrap_used`, `expect_used`, `panic`, `todo`, `unimplemented`, `indexing_slicing` | warn | workspace (test được phép: `clippy.toml`) |
| `dbg_macro`, `print_stdout`, `print_stderr` | warn; `deny` ở domain, ports | workspace, `lib.rs` |
| `wildcard_imports`, `enum_glob_use`, `mod_module_files`, `allow_attributes_without_reason` | warn | workspace |
| `wildcard_enum_match_arm`, `match_wildcard_for_single_variants` | warn | `lib.rs` của crate domain |
| `disallowed-methods`, `disallowed-types` (đồng hồ, file, mạng, tiến trình) | theo `clippy.toml` | tầng domain, ports |

"warn" chỉ cảnh báo khi đang viết (để không vướng); `check.ps1` chạy với `-D warnings` nên mọi cảnh báo thành lỗi trước khi commit.

> **Lưu ý về `clippy.toml`:** clippy chỉ đọc **một** file, file gần crate nhất. Vì vậy mỗi tầng trong `crates/` có
> `clippy.toml` riêng và lặp lại các thiết lập chung (`allow-unwrap-in-tests`...). Sửa thiết lập chung thì sửa ở cả 5 file.
