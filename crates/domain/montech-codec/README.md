# montech-codec

Đổi qua lại giữa byte và lệnh/phản hồi Montech RS-485. Thuần, không I/O.

**Tầng:** Lõi thuần (domain)  ·  **Thư mục:** `crates/domain/montech-codec`

## Input

- `&[u8]`: khung thô nhận từ đường truyền.
- Struct lệnh + serial trụ + epoch (do người gọi cung cấp, crate không đọc đồng hồ).

## Output

- `Vec<u8>`: khung `0x7E | Length | Cmd | Data | CRC | 0x7F`.
- Phản hồi đã giải mã (ACK, trạng thái) hoặc `FrameError`.

## Không làm

- Mở cổng serial hay đọc đồng hồ.
- Biết "khi nào nên mở khóa".
- Phụ thuộc `station-core` (đây là lớp dây, độc lập).

## Phụ thuộc

- Crate trong workspace được phép: không có
- Thư viện ngoài: chỉ `thiserror`, `serde`. Thêm cái khác phải sửa `scripts/deps-rules.json` (cố ý, để phải cân nhắc).
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Test cần có

Đã có chỗ trong `src/tests.rs`, đánh dấu `#[ignore]`. Viết xong thì bỏ `ignore`.

- [ ] `encodes_remote_on_frame_matching_vendor_example`: khung 0x01 ON của hãng: 7E 0B 01 D2 04 00 00 08 F9 DA 60 01 96 7F
- [ ] `crc_is_xor_from_length_to_last_data_byte`: CRC = XOR từ Length đến byte cuối của Data
- [ ] `multi_byte_fields_are_little_endian`: serial 1234 -> D2 04 00 00; epoch, lít đều little-endian
- [ ] `decodes_ack_success_and_failure_status`: status 0x00 thành công; 0x01, 0x02, 0x03, 0x05 là thất bại theo từng lệnh
- [ ] `decodes_extended_status_0x06_with_37_data_bytes`: phản hồi 0x06 có 37 byte data, đúng thứ tự trường
- [ ] `rejects_frame_with_bad_crc`: CRC sai thì trả FrameError
- [ ] `rejects_frame_with_wrong_length_or_missing_markers`: Length lệch, thiếu 0x7E hoặc 0x7F thì trả FrameError
- [ ] `decodes_real_captured_frames`: giải mã các khung thật đã thu (fixture trong station-testkit)

## Ghi chú

- Vector kiểm thử có sẵn trong `docs/02-montech-protocol.md` và `docs/isapi`... (khung ví dụ của hãng).
