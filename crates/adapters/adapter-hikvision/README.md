# adapter-hikvision

Nói chuyện ISAPI với máy chấm công Hikvision: nhận event, phát âm thanh, quản trị người/thẻ/mặt.

**Tầng:** Adapter  ·  **Thư mục:** `crates/adapters/adapter-hikvision`

## Input

- Cấu hình máy chấm công (từ server): IP, cổng, https, tên đăng nhập, mật khẩu (`TerminalEndpoint`).
- Luồng `alertStream` (multipart, mỗi sự kiện một phần JSON).
- `Prompt` cần phát (từ port `Announcer`).
- `TerminalCommand` (từ port `TerminalAdmin`).

## Output

- `IdentityEvent { terminal, credential, received_at, terminal_serial, terminal_time }` cho `IdentitySource`. `received_at` là giờ của **ta** (từ `Clock`), không phải giờ ghi trên sự kiện của máy.
- Luồng âm thanh G.711 µ-law 8 kHz xuống loa (TwoWayAudio), đúng nhịp 160 byte mỗi 20 ms.
- Kết quả từng lệnh ISAPI dạng `PortResult`: 5xx và mất kết nối là lỗi thử lại được; 4xx, `statusCode` khác 1 là `Rejected`.

## Không làm

- Gán vai trò tài xế hay xe (không biết, việc của `Directory`).
- Quyết định ghép hay mở khóa.
- Gọi adapter khác.
- Ghi mật khẩu ra log (kiểu `Secret`, `Debug` luôn che).

## Phụ thuộc

- Crate trong workspace được phép: `station-core`, `station-ports`
- Thư viện ngoài: `ureq` (HTTP), `md-5` (Digest), `serde_json`.
- Dev-dependency: `station-testkit`
- Luật đầy đủ: `scripts/deps-rules.json`. `scripts/check.ps1` kiểm tra.

## Cấu trúc `src/`

| Module | Việc |
|---|---|
| `digest` | Xác thực Digest (RFC 2617 và 7616, MD5, `qop=auth`): tách thử thách, tính `Authorization`. Thuần. |
| `http` | Trait `Http` (gửi một yêu cầu) và `StreamOpener` (mở `alertStream`), kiểu `HttpRequest`/`HttpResponse`; `UreqHttp` là bản thật dùng `ureq` kèm Digest. Hai trait này **nội bộ của adapter** để test không cần máy. |
| `pacing` | `PacedReader` đưa dữ liệu ra từng khung đúng mốc thời gian **tuyệt đối** (`n x 20 ms`, không trôi); `Ticker` giả trong test. |
| `event_mapper` | Dịch event thô: 5/0x01 thẻ, 5/0x26 vân tay, 5/0x4B mặt khớp thành `Credential`; 5/0x09, 0x27, 0x4C, 0x31 là máy tự từ chối; còn lại bỏ qua. Thuần. |
| `alert_stream` | `MultipartReader` (tách phần, chịu được thân nhị phân và thiếu `Content-Length`), `process_stream` (lọc, dịch, loại trùng theo `serialNo`), `HikvisionIdentitySource` (luồng nền tự nối lại, cài `IdentitySource`). |
| `terminal_admin` | `HikvisionTerminalAdmin` cài `TerminalAdmin`: dựng yêu cầu ISAPI cho từng lệnh (xem bảng dưới), tải ảnh mặt qua `ImageFetcher`. `UreqImageFetcher` đọc ảnh từ URL `http(s):` hoặc từ **tệp cục bộ** (`file:C:\anh.jpg`, `file:///C:/anh.jpg`, `file:/home/anh.jpg`; tối đa 8 MB, rỗng là `InvalidData`, thiếu là `Unavailable`): dùng cho catalog dev. |
| `announcer` | `HikvisionAnnouncer` cài `Announcer`: `open`, gửi âm thanh đúng nhịp, `close` (luôn đóng kênh). `PromptAudio` cấp âm thanh; `BeepAudio` bíp theo kiểu thông báo. |
| `g711` | PCM 16 bit sang µ-law, sinh tiếng bíp và khoảng lặng. |

## Lệnh ISAPI

| `TerminalCommand` | Yêu cầu | Chờ |
|---|---|---|
| `UpsertPerson` | `PUT /ISAPI/AccessControl/UserInfo/SetUp?format=json` (hiệu lực theo giờ địa phương của máy) | 15 s |
| `DeletePerson` | `PUT /ISAPI/AccessControl/UserInfo/Delete?format=json` | 60 s |
| `UpsertCard` | `PUT /ISAPI/AccessControl/CardInfo/SetUp?format=json` | 15 s |
| `DeleteCard` | `PUT /ISAPI/AccessControl/CardInfo/Delete?format=json` | 60 s |
| `DeleteAllCards` | `PUT /ISAPI/AccessControl/CardInfo/SetUp?format=json`, thân `{"CardInfo":{"employeeNo":"...","deleteCard":true}}` (không có `cardNo`): xóa HẾT thẻ của người, không xóa người (tài liệu A.40) | 60 s |
| `UpsertFace` | `PUT /ISAPI/Intelligent/FDLib/FDSetUp?format=json` (multipart: `FaceDataRecord` JSON + `FaceImage` JPEG) | 60 s |
| `DeleteFace` | `PUT /ISAPI/Intelligent/FDLib/FDSearch/Delete?format=json&FDID=1&faceLibType=blackFD` | 60 s |

Phát âm thanh (kênh 1): `PUT .../TwoWayAudio/channels/1/open`, rồi `PUT .../audioData` (chunked, 160 byte mỗi 20 ms), rồi `PUT .../close`.

`DeleteCard` chỉ còn công cụ dev dùng (gỡ tay); đồng bộ tự động của dịch vụ dùng `DeleteAllCards` rồi `UpsertCard` (xem `crates/domain/sync-planner/README.md`). **`DeleteAllCards` chưa thử trên máy thật**: tài liệu nói máy trả thành công dù người không tồn tại hoặc không có thẻ, nhưng `JSON_CardInfo` ghi `cardNo` là bắt buộc nên cần kiểm chứng bằng máy.

Định dạng JSON lấy từ `docs/isapi/` (Person-Based Access Control: `JSON_UserInfo`, `JSON_CardInfo`, `JSON_UserInfoDelCond`, `JSON_CardInfoDelCond`, `JSON_DelFaceRecord`).

## Test (57 test đạt, 2 cần thiết bị thật)

Chia theo phần, mỗi phần một file trong `src/tests/`:

- `digest.rs` (5): so với vector RFC 2617 (`6629fae4...`) và RFC 2069, tách header thật của máy, từ chối header sai, mật khẩu không lọt ra header.
- `g711.rs` (4): mẫu PCM sang µ-law đúng giá trị chuẩn, độ dài bíp, khoảng lặng.
- `event_mapper.rs` (8): thẻ, vân tay, mặt, `employeeNo` dạng số, bỏ sự kiện cửa, máy tự từ chối, thiếu mã số, JSON hỏng.
- `alert_stream.rs` (9): tách multipart (kể cả ảnh có chuỗi giống dòng phân cách, thiếu `Content-Length`, luồng bị cắt), lọc ảnh và XML, loại trùng theo serial, sự kiện hỏng không dừng luồng, luồng nền tự nối lại và không phát lại sự kiện đã thấy.
- `terminal_admin.rs` (11): JSON từng lệnh (kể cả xóa hết thẻ: `deleteCard: true`, không có `cardNo`), hiệu lực theo giờ địa phương, multipart của mặt, xóa dùng PUT chờ 60 s, phân loại phản hồi, máy lạ, đổi giờ địa phương (năm nhuận, qua nửa đêm).
- `announcer.rs` (7): thứ tự mở, gửi, đóng; khung 160 byte mỗi 20 ms; luôn đóng kênh khi gửi lỗi; mở bị từ chối thì dừng; mỗi thông báo một âm riêng.
- `pacing.rs` (4): mốc `0, 20, 40 ms`, đủ dữ liệu theo thứ tự, bộ đệm nhỏ không mất byte.

Cần máy thật (`#[ignore = "hardware"]`, chạy bằng `cargo test -- --ignored`): `hardware_alert_stream_receives_event_when_face_scanned`, `hardware_two_way_audio_plays_beep`.

## Bài học từ máy thật (DS-K1T342MFWX-E1, 20/11/2026)
- **`UserInfo/SetUp`:** máy từ chối `Valid.beginTime` năm 1970 (HTTP 400 `badJsonContent`); mốc mặc định phải từ 2000. Thông báo lỗi giờ kèm `subStatusCode` và `errorMsg` của máy.
- **TwoWayAudio:** `open` trả `sessionId`, và `audioData` cùng `close` phải kèm `?sessionId=`. `audioData` là kết nối giữ liên tục, máy có thể không trả lời nên hết hạn chờ sau khi gửi đủ thời lượng không phải lỗi.
- **Máy gửi dồn sự kiện cũ:** khi nối `alertStream`, máy gửi lại các lần quẹt chưa giao (đã gặp: quẹt từ 15 phút trước làm mở khóa bộ số). Sự kiện có giờ máy cũ hơn 15 giây so với giờ nhận bị bỏ (`MAX_EVENT_AGE_MS`). Giờ máy có kèm múi giờ nên so được tuyệt đối; sự kiện không có giờ thì vẫn nhận.
- **Nhịp phát:** để `ureq` gửi chunked thì bộ mã hóa gom khoảng 8 KB rồi gửi một cục (máy giả đo được 16000 byte đến cùng lúc), nên khai báo `Content-Length` để từng khung 160 byte đi đúng mỗi 20 ms. Mạch loa cần đệm khoảng lặng 0,8 giây đầu đoạn (`LEAD_IN_MS`).

## Chưa làm hoặc chưa kiểm chứng

- **`UreqHttp` chưa chạy trên máy thật** (không có máy trong lúc viết): chỉ biên dịch và qua clippy. Phần logic (Digest, dựng yêu cầu, tách luồng, nhịp phát) đã test; còn các điểm chỉ máy thật mới xác nhận được: tên phần multipart của `FDSetUp` (`FaceDataRecord`, `FaceImage`), việc `ureq` gửi từng khung ngay (không gộp) khi phát âm thanh, và firmware có báo `employeeNoString` hay `employeeNo`.
- **Chưa bù sự kiện `AcsEvent` bị lỡ khi đứt kết nối.** Hiện chỉ có `alertStream` và loại trùng; sự kiện xảy ra lúc đứt thì mất.
- **Chưa thu nhỏ ảnh mặt** trước khi đẩy (`docs/07-local-data.md` mục 2.3): ảnh phải đã đúng cỡ máy chấp nhận.
- **Chưa có giọng nói:** `BeepAudio` chỉ bíp. Muốn đọc câu cần cài `PromptAudio` đọc tệp âm thanh G.711 đã ghi sẵn.
- **Sự kiện máy tự từ chối** (không quyền, mặt không khớp...) được nhận biết nhưng chưa chuyển cho lõi, vì `IdentityEvent` chỉ mô tả credential được xuất trình.
- **Vân tay chưa đẩy xuống máy** (cách đẩy mẫu qua ISAPI chưa kiểm chứng); sự kiện vân tay khớp vẫn nhận được.
- Múi giờ của máy là tham số (`utc_offset_minutes`, Việt Nam là 420), vì máy chấm công dùng giờ địa phương của chính nó.

## Ghi chú

- Mỗi máy chấm công một kết nối (`UreqHttp`); `HikvisionTerminalAdmin` giữ bản đồ `TerminalId` sang kết nối, `HikvisionAnnouncer` giữ bản đồ `PumpId` sang kết nối (mỗi trụ một máy).
- Test chạy máy thật cần cấu hình thật; mật khẩu không bao giờ ghi ra log.