# Tầng: Port (trait)

Hợp đồng giữa lõi và thế giới ngoài. Chỉ khai báo trait và kiểu, không cài đặt.

| Crate | Việc | Input | Output |
|---|---|---|---|
| [`station-ports`](station-ports/README.md) | Các hợp đồng (trait) giữa lõi và thế giới ngoài. Chỉ khai báo, không có cài đặt. | Không có. | 12 port, mỗi port một module: xem bảng bên dưới. |

**Tầng này THUẦN.** `clippy.toml` cấm `Instant::now`, `SystemTime::now`, `sleep`, `std::fs`, `std::net`... và `scripts/check-deps.ps1` quét mã nguồn tìm `async`, `tokio`, `std::fs/net/thread/process`.
