# Tầng: Test support

Bản giả (fake) của các port, bộ test hợp đồng, dữ liệu mẫu. Chỉ dùng làm dev-dependency.

| Crate | Việc | Input | Output |
|---|---|---|---|
| [`station-testkit`](station-testkit/README.md) | Bản giả (fake) của mọi port, bộ test hợp đồng (contract) và dữ liệu mẫu thật. | Kịch bản do bài test dựng: chuỗi credential, trạng thái bộ số, mốc thời gian. | Bản giả cài các port, và hàm test hợp đồng cho từng port. |

Tầng này được làm I/O. `clippy.toml` ở đây chỉ giữ thiết lập chung.
