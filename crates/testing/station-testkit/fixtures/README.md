# Dữ liệu mẫu (fixtures)

Dữ liệu THẬT đã thu từ thiết bị, dùng cho test. Dữ liệu thật quan trọng hơn dữ liệu tự bịa vì nó chứa quirk
mà tài liệu không nói (echo, byte lạ, thứ tự trường).

## Cần bổ sung (bạn tự làm)

| File | Nội dung | Dùng cho |
|---|---|---|
| `montech_frames.txt` | Khung hex đã thu từ bộ số, mỗi dòng một khung, kèm chú thích `# ...`. Nguồn: `docs/02-montech-protocol.md` | `montech-codec`, `adapter-montech-serial` |
| `montech_vendor_examples.txt` | Các khung ví dụ trong tài liệu hãng (0x01 ON, 0x02, 0x03, 0x04, 0x05, 0x06) | `montech-codec` |
| `isapi_events/*.json` | Event thật từ `alertStream` (mặt khớp, thẻ hợp lệ, thẻ lạ, cửa mở...) đã **bỏ thông tin cá nhân** | `adapter-hikvision` |

## Quy ước
- Một file một chủ đề, tên chữ thường và gạch dưới.
- Không đưa mật khẩu, token, ảnh mặt, mẫu vân tay vào fixture.
- Mỗi fixture có chú thích nguồn và ngày thu.
