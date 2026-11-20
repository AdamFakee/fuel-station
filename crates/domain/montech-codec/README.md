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

## API

- `encode_request(Header, Request) -> Vec<u8>`: `Request` là `SetRemoteControl`, `SetPumpPermission`, `SetVolumeMl`, `ReadStatus`,
  `PrintReceipt`, `ReadExtendedStatus`.
- `decode_reply(&[u8]) -> Result<Reply, FrameError>`: `Reply` là `Ack`, `Status` (0x04), `ExtendedStatus` (0x06).
- `crc(&[u8]) -> u8`: XOR từ `Length` đến hết `Data`.
- `Header { serial, epoch }`: có trong mọi lệnh và phản hồi.

## Test (19 test, đều đạt)

Mã hóa: `encodes_remote_on_frame_matching_vendor_example`, `encodes_every_vendor_example_request`,
`pump_permission_is_inverted_compared_to_remote_control`, `crc_is_xor_from_length_to_last_data_byte`,
`multi_byte_fields_are_little_endian`.

Giải mã: `decodes_ack_success_and_failure_status`, `allow_request_frame_decodes_as_a_successful_ack`,
`decodes_status_0x04_with_21_data_bytes`, `decodes_extended_status_0x06_with_37_data_bytes`,
`real_extended_status_cost_matches_price_times_volume`, `decodes_real_captured_frames`.

Khung hỏng: `rejects_frame_with_bad_crc`, `rejects_frame_with_wrong_length_or_missing_markers`,
`rejects_truncated_and_empty_input_without_panicking`, `rejects_unknown_command`, `rejects_reply_with_wrong_data_length`,
`rejects_unknown_pump_state`, `status_example_in_doc_has_a_crc_typo`; khứ hồi: `every_encoded_request_passes_frame_validation`.

## Ghi chú

- Khung mẫu (ví dụ của hãng và khung thật) nằm thẳng trong `src/tests.rs`, lấy từ `docs/02-montech-protocol.md`. Không dùng fixture của
  `station-testkit` vì crate này không được phụ thuộc crate nào trong workspace.
- `PumpPermission::{Allow, Deny}` che chuyện byte của 0x02 ngược với 0x01 (cho phép là `0x00`).
- Ví dụ 0x04 trong tài liệu hãng ghi CRC `0xBF` nhưng XOR đúng là `0xBB`: codec từ chối khung đó (có test ghi lại).
- ACK thành công của `0x02 Allow` giống hệt khung gửi đi, nên `decode_reply` khung gửi của chính mình ra `Ack` thành công. Chống echo
  trên USB-RS485 là việc của `adapter-montech-serial`, không phải của codec.
- ACK thất bại giữ mã status thô (`Failed { code }`), không kiểm mã có khớp lệnh hay không.
