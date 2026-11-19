# crates/

Mã nguồn chạy thật của dự án, chia thành 5 tầng theo kiến trúc Ports and Adapters
(giải thích và hoạt ảnh các luồng: `docs/architecture.html`).

```text
crates/
├── domain/     Lõi thuần: FSM, luật, kiểu chung, codec. Không I/O.
├── ports/      Hợp đồng (trait) giữa lõi và thế giới ngoài.
├── adapters/   Cài các port bằng thiết bị thật: máy chấm công, bộ số, SQLite, cloud.
├── testing/    Bản giả của các port, test hợp đồng, dữ liệu mẫu thật.
└── app/        edge-service: nối mọi thứ lại, chạy task nền.
```

## Ai được phụ thuộc ai

```text
app ──▶ adapters ──▶ ports ──▶ domain (station-core)
 │                     ▲
 └──▶ domain (FSM, policy, planner)
testing ──▶ ports, station-core, montech-codec        (adapters và app dùng testing làm dev-dependency)
```

| Tầng | Crate trong workspace được phép | Dev-dependency | Thư viện ngoài |
|---|---|---|---|
| `domain` | `station-core` (riêng `station-core` và `montech-codec`: không gì cả) | không | chỉ `thiserror`, `serde` |
| `ports` | `station-core` | không | chỉ `thiserror`, `serde` |
| `adapters` | `station-core`, `station-ports` (`adapter-montech-serial` thêm `montech-codec`) | `station-testkit` | tự do |
| `testing` | `station-core`, `station-ports`, `montech-codec` | không | tự do |
| `app` | tất cả, trừ `station-testkit` | `station-testkit` | tự do |

**Adapter không phụ thuộc adapter khác. Lõi không phụ thuộc adapter.** Luật này nằm ở `scripts/deps-rules.json`
và được `scripts/check-deps.ps1` ép (xem `docs/08-conventions.md`).

## Thêm một crate mới

1. Tạo thư mục `crates/<tầng>/<tên>/` với `Cargo.toml` (copy từ crate cùng tầng; có `[lints] workspace = true`).
2. Thêm vào `members` và `default-members` của `Cargo.toml` gốc, và vào `[workspace.dependencies]`.
3. Nếu cần ngoại lệ phụ thuộc, sửa `scripts/deps-rules.json` (có chủ đích, kèm lý do ở commit).
4. Viết `README.md` (Input, Output, Không làm), `src/lib.rs` có doc `//!`, `src/tests.rs`.
5. Chạy `.\scripts\check.ps1`.

## Tầng và thư mục khác ngoài `crates/`

- `tools/dev-console/`: **công cụ dev** (Tauri) để xem và kiểm tra khi phát triển. Workspace riêng, không vào `cargo test` hay `check.ps1`,
  không triển khai. Xem `tools/dev-console/README.md`.
- `lessons/`, `sandbox/`: chỗ học Rust, **không bị** luật của dự án (lint, ranh giới). Gọi bằng `cargo run -p lessons --example l00_hello`.
- `docs/`: tài liệu. `scripts/`: kiểm tra. `deploy/`: cách đưa lên mini server.
