# adapter-hikvision

Nói chuyện ISAPI với máy chấm công Hikvision: nhận event, phát âm thanh, quản trị người/thẻ/mặt.

**Tầng:** Adapter  ·  **Thư mục:** `crates/adapters/adapter-hikvision`

## Input

- Cấu hình máy chấm công (từ server): IP, cổng, https, tên đăng nhập, mật khẩu.
- Event thô từ `alertStream` (JSON, multipart) và truy vấn bù `AcsEvent`.
- `Notice` cần phát (từ port `Announcer`).
- `TerminalOp` (từ port `TerminalAdmin`).

## Output

- `Credential { cách, mã số, thời điểm, event serial }` cho `IdentitySource`.
- Luồng âm thanh G.711 µ-law 8 kHz xuống loa (TwoWayAudio).
- Kết quả từng lệnh ISAPI dạng `PortResult`.

## Không làm

- Gán vai trò tài xế hay xe (không biết, việc của `Directory`).
- Quyết định ghép hay mở khóa.
- Gọi adapter khác.

## Phụ thuộc

- Crate trong workspace được phép: `station-core`, `station-ports`
- Dev-dependency: `station-testkit`
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Cấu trúc `src/`

| Module | Việc |
|---|---|
| `digest` | Xác thực Digest (RFC 7616), tính header Authorization. |
| `alert_stream` | Kết nối `alertStream`, tách multipart, nối lại khi ngắt, bù event bị lọt bằng `AcsEvent`. Cài `IdentitySource`. |
| `event_mapper` | Dịch event thô (major/minor) thành `Credential`. Bảng: 5/0x01 thẻ hợp lệ, 5/0x26 vân tay khớp, 5/0x4B mặt khớp; 5/0x09, 5/0x27, 5/0x4C, 5/0x31 là thất bại. |
| `announcer` | TwoWayAudio: `open`, đẩy khung 160 byte mỗi 20 ms, `close`. Cài `Announcer`. |
| `terminal_admin` | ISAPI `UserInfo/SetUp`, `CardInfo/SetUp`, `FDSetUp`, xóa bằng PUT (timeout 60 s). Cài `TerminalAdmin`. |
| `g711` | Đổi PCM 16-bit 8 kHz sang G.711 µ-law. |

## Test cần có

Đã có chỗ trong `src/tests.rs`, đánh dấu `#[ignore]`. Viết xong thì bỏ `ignore`.

- [ ] `maps_face_match_event_to_face_credential`: 5/0x4B -> Credential Face, mã số = employeeNo
- [ ] `maps_card_event_to_card_credential`: 5/0x01 -> Credential Card, mã số = cardNo
- [ ] `maps_fingerprint_match_event`: 5/0x26 -> Credential Fingerprint
- [ ] `ignores_door_and_other_non_identity_events`: 5/21, 5/22 và các event không phải xác thực bị bỏ qua
- [ ] `deduplicates_event_seen_via_stream_and_backfill`: cùng serial không phát hai lần
- [ ] `digest_header_matches_known_vector`: so với vector Digest đã biết
- [ ] `g711_encodes_known_samples`: mẫu PCM -> µ-law đúng giá trị
- [ ] `announcer_sends_160_byte_frames_in_realtime_pacing`: khung 160 byte, nhịp 20 ms (dùng bộ đếm giờ giả)
- [ ] `delete_card_uses_put_with_long_timeout`: xóa dùng PUT, timeout 60 s
- [ ] `hardware_alert_stream_receives_event_when_face_scanned`: cần thiết bị thật
- [ ] `hardware_two_way_audio_plays_beep`: cần thiết bị thật

## Ghi chú

- Test cần máy thật đánh dấu `#[ignore = "hardware"]`, chạy bằng `cargo test -- --ignored`.
- Mỗi máy chấm công một thể hiện của adapter (3 trụ = 3 máy). **Không ghi mật khẩu ra log.**
