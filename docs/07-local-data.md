# Thiết kế dữ liệu cục bộ (local data), outbox và auth log

Trạng thái: **bản thiết kế**, chưa có code. Dữ liệu cục bộ là nguồn sự thật để hệ thống quyết định cho đổ hay không
(xem `docs/04-architecture.md` mục 7). Máy chấm công chỉ báo "cách xác thực và mã số", không báo vai trò.

## 1. Nghiệp vụ và quyết định rút ra

| Nghiệp vụ | Quyết định thiết kế |
|---|---|
| Có hai đối tượng cần quản lý: **xe** và **tài xế** | một bảng `party` có cột `kind` (`driver` hoặc `vehicle`) |
| Tài xế xác thực bằng **vân tay, thẻ NFC hoặc khuôn mặt** | một tài xế có nhiều `credential`, method là `fingerprint`, `card` hoặc `face` |
| Xe chỉ có **thẻ NFC** | ràng buộc ở mức cơ sở dữ liệu: xe chỉ được có `credential` method `card` |
| Lượng xăng **không giới hạn** | không có cột hạn mức, không có luật `OverLimit`. Xem mục 4 |
| Cần **outbox** | bảng `outbox` ghi cùng giao dịch với dữ liệu nghiệp vụ, rồi một task đẩy đi. Xem mục 5 |
| Cần **log xác thực** | bảng `auth_log`, ghi tại các mốc ở mục 6 |
| Tài xế và xe **không gắn với trụ**, bơm ở đâu cũng được; trụ chỉ để thống kê, chống thất thoát | danh mục đẩy xuống mọi máy chấm công; `fuel_session.pump_id` (kèm `pump_name`) ghi lại trụ nào. Xem mục 2.4 |
| Cấu hình trụ, cảm biến (cổng COM), máy chấm công **lấy từ server**, không sửa tại chỗ | bảng `pump`, `sensor`, `terminal`, đồng bộ cùng danh mục. Xem mục 2.4 |

Xác nhận từ máy chấm công DS-K1T342MFWX-E1 (firmware V4.48.40): máy báo hỗ trợ vân tay
(`isSupportFingerPrintCfg`, `hasFingerprint`). Mã event nhóm 5 (Other Events) dùng để nhận diện:

| Cách xác thực | Thành công | Thất bại |
|---|---|---|
| Thẻ | `5/0x01` Valid Card Authentication Completed | `5/0x09` Card No. Not Exist |
| Vân tay | `5/0x26` Fingerprint Matched | `5/0x27` Mismatched, `5/0x31` Fingerprint Not Exists |
| Khuôn mặt | `5/0x4B` Face Authentication Completed | `5/0x4C` Face Authentication Failed |

## 2. Mô hình dữ liệu

```text
party (driver | vehicle) 1 ──── n credential (face | fingerprint | card)
party 1 ──── n fuel_session ──── 0..1 sale
party, credential ──ghi lại──▶ auth_log        (mọi thứ ghi nghiệp vụ ──▶ outbox cùng giao dịch)
```

### 2.1. Schema SQLite

```sql
-- Cấu hình trạm: LẤY TỪ SERVER, không sửa tại máy cục bộ. Ghi duy nhất bởi PartyRepo.apply (xem mục 2.4).
CREATE TABLE pump (                        -- THÔNG TIN TRỤ
  id         INTEGER PRIMARY KEY,          -- mã trụ do server cấp (không đổi khi thay cảm biến)
  name       TEXT NOT NULL,                -- vd 'Trụ 1'
  note       TEXT,                         -- ghi chú tùy ý (vị trí, loại nhiên liệu...)
  enabled    INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0,1)),   -- bật, tắt trụ
  cloud_id   TEXT UNIQUE,
  version    INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL
);
CREATE TABLE sensor (                      -- CẢM BIẾN của trụ: bộ số Montech, nói chuyện qua cổng COM
  pump_id    INTEGER PRIMARY KEY REFERENCES pump (id),         -- một trụ một cảm biến
  serial     INTEGER NOT NULL,             -- địa chỉ RS-485 của bộ số, CÓ THỂ TRÙNG giữa các trụ (mặc định 1234); cảm biến nhận diện theo (com_port, serial)
  com_port   TEXT NOT NULL UNIQUE,         -- mỗi trụ một cổng COM RIÊNG, do người vận hành quy hoạch trên server, vd 'COM7'
  baud       INTEGER NOT NULL DEFAULT 9600,
  cloud_id   TEXT UNIQUE,
  version    INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL
);
CREATE TABLE terminal (                    -- CẤU HÌNH MÁY CHẤM CÔNG của trụ
  id         TEXT PRIMARY KEY,             -- mã do server cấp, vd 'T1'
  pump_id    INTEGER NOT NULL UNIQUE REFERENCES pump (id),     -- một trụ một máy chấm công
  host       TEXT NOT NULL,                -- IP tĩnh
  port       INTEGER NOT NULL DEFAULT 80 CHECK (port BETWEEN 1 AND 65535),
  https      INTEGER NOT NULL DEFAULT 0 CHECK (https IN (0,1)),
  username   TEXT NOT NULL,
  password   TEXT NOT NULL,                -- server gửi kèm (mạng LAN). KHÔNG ghi ra log, KHÔNG có trong view
  cloud_id   TEXT UNIQUE,
  version    INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL,
  UNIQUE (host, port)                      -- hai máy chấm công không thể cùng một địa chỉ
);

-- Xem gộp cấu hình trạm để kiểm tra bằng mắt (không có mật khẩu)
CREATE VIEW station_config AS
SELECT p.id AS pump_id, p.name AS pump_name, p.enabled,
       s.serial AS sensor_serial, s.com_port, s.baud,
       t.id AS terminal_id, t.host, t.port, t.https
FROM pump p
LEFT JOIN sensor s   ON s.pump_id = p.id
LEFT JOIN terminal t ON t.pump_id = p.id;

-- Điểm bất thường của cấu hình (rỗng là tốt). COM trùng, IP trùng đã bị ràng buộc UNIQUE chặn nên không cần ở đây
CREATE VIEW station_config_issues AS
SELECT p.id AS pump_id, 'trụ chưa có cảm biến' AS issue FROM pump p
 WHERE NOT EXISTS (SELECT 1 FROM sensor s WHERE s.pump_id = p.id)
UNION ALL
SELECT p.id, 'trụ chưa có máy chấm công' FROM pump p
 WHERE NOT EXISTS (SELECT 1 FROM terminal t WHERE t.pump_id = p.id);

-- Tài xế và xe: một bảng, phân biệt bằng kind
CREATE TABLE party (
  id          INTEGER PRIMARY KEY,
  code        TEXT    NOT NULL UNIQUE CHECK (code GLOB '[A-Za-z0-9]*' AND length(code) <= 32),
                      -- mã dùng làm employeeNo khi đẩy người xuống máy chấm công
  kind        TEXT    NOT NULL CHECK (kind IN ('driver','vehicle')),
  name        TEXT    NOT NULL,
  plate       TEXT,   -- biển số, chỉ dùng cho xe
  status      TEXT    NOT NULL DEFAULT 'active' CHECK (status IN ('active','blocked','inactive')),
  valid_from  INTEGER,            -- epoch giây, NULL = không giới hạn đầu
  valid_to    INTEGER,            -- epoch giây, NULL = không giới hạn cuối
  created_at  INTEGER NOT NULL,
  updated_at  INTEGER NOT NULL,
  cloud_id    TEXT UNIQUE,                -- mã bên cloud (NULL nếu tạo tại chỗ)
  version     INTEGER NOT NULL DEFAULT 0, -- version của bản ghi này (tăng mỗi lần đổi), để so khi đồng bộ
  UNIQUE (id, kind),              -- để credential tham chiếu được cả id lẫn kind
  CHECK (kind = 'vehicle' OR plate IS NULL)
);

-- Phương tiện xác thực của một party
CREATE TABLE credential (
  id          INTEGER PRIMARY KEY,
  party_id    INTEGER NOT NULL,
  party_kind  TEXT    NOT NULL,
  method      TEXT    NOT NULL CHECK (method IN ('face','fingerprint','card')),
  external_id TEXT    NOT NULL,
              -- card: cardNo do máy báo. face, fingerprint: employeeNo (= party.code)
  status      TEXT    NOT NULL DEFAULT 'active' CHECK (status IN ('active','revoked')),
  created_at  INTEGER NOT NULL,
  revoked_at  INTEGER,
  cloud_id    TEXT UNIQUE,
  version     INTEGER NOT NULL DEFAULT 0,
  FOREIGN KEY (party_id, party_kind) REFERENCES party (id, kind),
  -- NGHIỆP VỤ: xe chỉ có thẻ NFC; tài xế có cả ba
  CHECK (party_kind = 'driver' OR method = 'card')
);
-- Một mã số chỉ thuộc về một party đang hiệu lực
CREATE UNIQUE INDEX ux_credential_active ON credential (method, external_id) WHERE status = 'active';

-- Một lượt đổ: từ lúc ghép cặp tài xế + xe đến khi có giao dịch
CREATE TABLE fuel_session (
  id             INTEGER PRIMARY KEY,
  driver_id      INTEGER NOT NULL REFERENCES party(id),
  vehicle_id     INTEGER NOT NULL REFERENCES party(id),
  driver_cred_id INTEGER NOT NULL REFERENCES credential(id),
  vehicle_cred_id INTEGER NOT NULL REFERENCES credential(id),
  pump_id        INTEGER NOT NULL,          -- TRỤ nào (để thống kê, chống thất thoát). Không FK: trụ có thể bị gỡ sau này
  pump_name      TEXT NOT NULL,             -- ảnh chụp tên trụ lúc đó
  paired_at      INTEGER NOT NULL,          -- ms, đồng hồ của ta
  unlocked_at    INTEGER,
  state          TEXT NOT NULL DEFAULT 'paired'
                 CHECK (state IN ('paired','unlocking','ready','pumping',          -- đang chạy
                                  'completed','enable_failed','timed_out','aborted','cancelled')),  -- trạng thái cuối
  state_changed_at INTEGER NOT NULL,        -- ms, do ứng dụng đặt cùng lúc đổi state
  closed_at      INTEGER                    -- đặt khi vào trạng thái cuối
);

-- FSM trong dữ liệu: chỉ liệt kê "đi được từ đâu tới đâu" (không có điều kiện: điều kiện thuộc về pump-fsm)
CREATE TABLE session_transition (
  from_state TEXT NOT NULL,
  to_state   TEXT NOT NULL,
  PRIMARY KEY (from_state, to_state)
) WITHOUT ROWID;
INSERT INTO session_transition VALUES
  ('paired','unlocking'), ('paired','cancelled'),
  ('unlocking','ready'), ('unlocking','enable_failed'), ('unlocking','cancelled'),
  ('ready','pumping'), ('ready','timed_out'), ('ready','cancelled'),
  ('pumping','completed'), ('pumping','aborted');
-- trạng thái cuối (completed, enable_failed, timed_out, aborted, cancelled) không có dòng đi ra: không đổi được nữa

CREATE TRIGGER trg_session_guard BEFORE UPDATE OF state ON fuel_session
WHEN NEW.state <> OLD.state
 AND NOT EXISTS (SELECT 1 FROM session_transition WHERE from_state = OLD.state AND to_state = NEW.state)
BEGIN SELECT RAISE(ABORT, 'invalid fuel_session transition'); END;

-- Lịch sử đổi trạng thái: tự ghi trong cùng giao dịch, không thể quên
CREATE TABLE session_event (
  id         INTEGER PRIMARY KEY,
  session_id INTEGER NOT NULL REFERENCES fuel_session(id),
  from_state TEXT,
  to_state   TEXT NOT NULL,
  at_ms      INTEGER NOT NULL
);
CREATE TRIGGER trg_session_created AFTER INSERT ON fuel_session
BEGIN INSERT INTO session_event(session_id, from_state, to_state, at_ms) VALUES (NEW.id, NULL, NEW.state, NEW.state_changed_at); END;
CREATE TRIGGER trg_session_logged AFTER UPDATE OF state ON fuel_session
WHEN NEW.state <> OLD.state
BEGIN INSERT INTO session_event(session_id, from_state, to_state, at_ms) VALUES (NEW.id, OLD.state, NEW.state, NEW.state_changed_at); END;

-- Giao dịch bơm (mỗi lượt có tối đa một)
CREATE TABLE sale (
  id           INTEGER PRIMARY KEY,
  session_id   INTEGER NOT NULL UNIQUE REFERENCES fuel_session(id),
  sensor_serial INTEGER NOT NULL,           -- serial bộ số đã bán lượt này
  seq          INTEGER NOT NULL,            -- số thứ tự lần bơm do bộ số báo
  pumped_ml    INTEGER NOT NULL,
  cost_raw     INTEGER,                     -- giữ dạng RAW như bộ số trả
  price_raw    INTEGER,
  total_ml     INTEGER,                     -- tổng tích lũy sau lần bơm
  total_cash_raw INTEGER,
  raw_hex      TEXT,                        -- khung gốc, để đối soát
  started_at   INTEGER, finished_at INTEGER,
  driver_name  TEXT NOT NULL, vehicle_name TEXT NOT NULL, plate TEXT,  -- ảnh chụp lúc bán
  UNIQUE (pump_id, seq)                     -- chống ghi trùng cùng một lần bơm của cùng một trụ (sale có cột pump_id; serial chỉ để đối soát)
);

-- Nhật ký xác thực (chỉ thêm, không sửa, không xóa theo nghiệp vụ)
CREATE TABLE auth_log (
  id           INTEGER PRIMARY KEY,
  at_ms        INTEGER NOT NULL,            -- đồng hồ của ta
  kind         TEXT NOT NULL CHECK (kind IN ('credential','pair_formed','pair_expired','unlock_requested','unlock_ok','unlock_failed')),
  pump_id      INTEGER,                                              -- trụ nào (để thống kê theo trụ)
  terminal_id  TEXT, terminal_serial INTEGER, terminal_time TEXT,   -- từ event của máy (nếu có)
  method       TEXT, external_id TEXT,
  party_id     INTEGER, party_kind TEXT, party_name TEXT,           -- ảnh chụp lúc xác thực
  decision     TEXT CHECK (decision IN ('accept','reject')),
  reason       TEXT,                                                 -- Unknown, WrongKind, Blocked, Expired, NotYetValid, DirectoryError
  session_id   INTEGER REFERENCES fuel_session(id),
  detail       TEXT                                                  -- JSON, thông tin thêm
);
CREATE UNIQUE INDEX ux_auth_terminal_event ON auth_log (terminal_id, terminal_serial)
  WHERE kind = 'credential' AND terminal_serial IS NOT NULL;         -- cùng một event không ghi hai lần
CREATE INDEX ix_auth_at ON auth_log (at_ms);

-- Hộp thư đi: xem mục 5
CREATE TABLE outbox (
  id              INTEGER PRIMARY KEY,                -- thứ tự gửi
  idempotency_key TEXT NOT NULL UNIQUE,               -- vd "sale:3:49" (trụ 3, lần bơm 49) để phía nhận chống trùng
  topic           TEXT NOT NULL,                      -- vd "sale.completed", "session.closed"
  payload         TEXT NOT NULL,                      -- JSON
  created_at      INTEGER NOT NULL,
  status          TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','sent','dead')),
  attempts        INTEGER NOT NULL DEFAULT 0,
  next_attempt_at INTEGER NOT NULL,
  last_error      TEXT,
  sent_at         INTEGER
);
CREATE INDEX ix_outbox_due ON outbox (status, next_attempt_at);
-- Outbox cũng là một FSM nhỏ: pending -> sent (cuối), pending -> dead, dead -> pending (người vận hành gửi lại)
CREATE TRIGGER trg_outbox_sent_final BEFORE UPDATE OF status ON outbox
WHEN OLD.status = 'sent' AND NEW.status <> 'sent'
BEGIN SELECT RAISE(ABORT, 'sent outbox row is final'); END;
CREATE TRIGGER trg_outbox_immutable BEFORE UPDATE OF topic, payload, idempotency_key ON outbox
BEGIN SELECT RAISE(ABORT, 'outbox content is immutable'); END;

-- auth_log chỉ thêm, không sửa
CREATE TRIGGER trg_auth_append_only BEFORE UPDATE ON auth_log
BEGIN SELECT RAISE(ABORT, 'auth_log is append-only'); END;

-- Đồng bộ danh mục cloud -> cục bộ -> máy chấm công (luồng 6 đến 8 trong architecture.html)
CREATE TABLE sync_cursor (               -- đã kéo từ cloud tới đâu
  source     TEXT PRIMARY KEY,           -- vd 'cloud'
  cursor     TEXT NOT NULL,
  updated_at INTEGER NOT NULL
);
CREATE TABLE terminal_sync (             -- mỗi NGƯỜI cần có trên một máy chấm công (hồ sơ, thẻ, khuôn mặt đi chung một dòng)
  terminal_id     TEXT    NOT NULL REFERENCES terminal (id),
  kind            TEXT    NOT NULL CHECK (kind IN ('party','credential')),   -- chỉ còn 'party' (migration 0006 xóa 'credential')
  ref_id          INTEGER NOT NULL,      -- party.id
  desired_version INTEGER NOT NULL,      -- "thế hệ" của dòng: tăng 1 mỗi lần người hoặc thẻ, mặt của người đổi
  pushed_version  INTEGER NOT NULL DEFAULT 0,   -- thế hệ đã đẩy
  state           TEXT    NOT NULL DEFAULT 'pending' CHECK (state IN ('pending','synced','failed','dead')),
  attempts        INTEGER NOT NULL DEFAULT 0,
  next_attempt_at INTEGER NOT NULL DEFAULT 0,
  last_error      TEXT,
  updated_at      INTEGER NOT NULL,
  pushed_fingerprint TEXT,               -- dấu vân tay (băm) của trạng thái đã đẩy THÀNH CÔNG; trống = máy chưa nhận đủ, cần đẩy cả chuỗi (migration 0006)
  PRIMARY KEY (terminal_id, kind, ref_id),
  CHECK (state <> 'synced' OR pushed_version >= desired_version)   -- "đã đồng bộ" thì phải đã đẩy đủ thế hệ
) WITHOUT ROWID;
CREATE INDEX ix_terminal_sync_due ON terminal_sync (state, next_attempt_at);
-- FSM: pending -> synced | failed ; failed -> pending (đến hạn thử lại) | dead (quá số lần) ;
--      dead -> pending (người vận hành gửi lại) ; synced -> pending (có thay đổi mới)
-- Cấm: synced -> failed, synced -> dead, pending -> dead (phải thử và lỗi trước)
CREATE TRIGGER trg_terminal_sync_guard BEFORE UPDATE OF state ON terminal_sync
WHEN NEW.state <> OLD.state AND NOT (
     (OLD.state = 'pending' AND NEW.state IN ('synced','failed'))
  OR (OLD.state = 'failed'  AND NEW.state IN ('pending','dead'))
  OR (OLD.state = 'dead'    AND NEW.state = 'pending')
  OR (OLD.state = 'synced'  AND NEW.state = 'pending'))
BEGIN SELECT RAISE(ABORT, 'invalid terminal_sync transition'); END;
```

Ghi chú chọn thiết kế:
- **Ràng buộc "xe chỉ có thẻ NFC" nằm ở cơ sở dữ liệu**, không chỉ ở code: khóa ngoại ghép `(party_id, party_kind)` cùng
  `CHECK (party_kind = 'driver' OR method = 'card')` làm cho việc gắn vân tay hoặc mặt cho xe là **không thể**.
- Tra cứu: thẻ thì tra `credential (method='card', external_id = cardNo)`. Mặt và vân tay thì máy báo `employeeNo`,
  tra `credential (method, external_id = employeeNo)`. `employeeNo` chính là `party.code` ta đã đẩy xuống máy.
- Dữ liệu cũ không bị mất khi sửa danh mục: `sale` và `auth_log` lưu **ảnh chụp** tên, biển số tại thời điểm đó.
- Thu hồi một phương tiện: đặt `credential.status = 'revoked'`, không xóa dòng (giữ vết cho nhật ký).
- Tiền và lít giữ dạng số nguyên RAW như bộ số trả, không dùng số thực.

### 2.2. Trạng thái trong dữ liệu (kiểu FSM)

Trạng thái của một lượt đổ được lưu thành `fuel_session.state` và được DB **chặn bước nhảy sai**. Nhưng **logic quyết
định vẫn ở lõi** (`pump-fsm`): DB không biết "khi nào được mở khóa", chỉ biết "từ `ready` không thể nhảy thẳng sang
`completed`". Đây là phòng thủ nhiều lớp: lõi sai hoặc có ai ghi tay vào DB thì DB vẫn không cho trạng thái vô lý.

```text
paired ──▶ unlocking ──▶ ready ──▶ pumping ──▶ completed
   │           │           │          └──────▶ aborted
   │           │           └──────▶ timed_out
   │           └──────▶ enable_failed
   └─ (paired, unlocking, ready) ──▶ cancelled
```

| Nguyên tắc | Cách làm |
|---|---|
| Chỉ liệt kê đường đi, không viết điều kiện | bảng `session_transition` (từ, tới). Điều kiện nằm ở `pump-fsm` |
| Trạng thái cuối bất biến | không có dòng đi ra từ `completed`, `enable_failed`, `timed_out`, `aborted`, `cancelled` |
| Chặn bước nhảy sai | trigger `trg_session_guard` từ chối `UPDATE` không có trong bảng |
| Có lịch sử | trigger tự thêm dòng vào `session_event` trong cùng giao dịch, không thể quên |
| Đổi trạng thái và ghi outbox cùng giao dịch | khi vào trạng thái cuối, adapter ghi `outbox` cùng lúc |
| Cập nhật có điều kiện | ứng dụng dùng `UPDATE ... WHERE id = ? AND state = <trạng thái cũ>` và kiểm tra số dòng bị ảnh hưởng, để hai tiến trình không đè nhau |
| Khởi động lại | cột bơm luôn bị khóa lúc khởi động, nên mọi phiên đang ở `paired`, `unlocking`, `ready`, `pumping` được đóng thành `aborted` (hoặc `cancelled` nếu chưa bơm) rồi mới nhận việc |

Trạng thái của **cột bơm** (`LOCKED`, `ENABLING`, `READY`, `PUMPING`, `LOCKING`, `FAULTED`) là trạng thái của thiết bị,
sống trong `pump-fsm`, **không lưu vào DB** vì khởi động lại luôn khóa. `FAULTED` (khóa không được) ghi vào log cảnh
báo, không đổi trạng thái của phiên đã hoàn tất.

Outbox cũng là FSM nhỏ: `pending → sent` (cuối), `pending → dead`, `dead → pending` (người vận hành gửi lại). Dòng
`sent` không đổi lại được, nội dung (`topic`, `payload`, `idempotency_key`) không sửa được. `auth_log` chỉ thêm, không sửa.

### 2.3. Đồng bộ danh mục: cloud → cục bộ → máy chấm công

Hoạt ảnh các luồng 6 đến 8 ở `docs/architecture.html`. Nguyên tắc:

| Nguyên tắc | Cách làm |
|---|---|
| **Dữ liệu cục bộ là nguồn sự thật**, máy chấm công chỉ là bản sao | thay đổi từ cloud ghi vào DB cục bộ trước, rồi mới đẩy xuống máy |
| Thu hồi có hiệu lực ngay | `credential.status = revoked` làm `Directory` trả "bị thu hồi" tức thì, dù máy chưa kịp xóa thẻ |
| Kéo thay đổi, không kéo toàn bộ | `sync_cursor` lưu mốc đã kéo tới; cloud trả các thay đổi có version lớn hơn |
| **Áp thay đổi trong một giao dịch** | áp vào `party`, `credential`; đặt `terminal_sync` thành `pending`; dời cursor. Lỗi giữa chừng thì không dời cursor |
| Áp lại không hại (idempotent) | chỉ áp thay đổi có `version` lớn hơn `party.version` hoặc `credential.version` hiện có; tới trùng thì bỏ qua |
| **Đồng bộ xuống máy: MỘT NGƯỜI MỘT THAO TÁC** | `terminal_sync` chỉ có dòng `kind = 'party'`; người hoặc thẻ, mặt của người đổi thì dòng của người đó trên mọi máy về `pending` |
| So bằng **dấu vân tay**, không so phiên bản từng bản ghi | `sync-planner::person_fingerprint` băm trạng thái mong muốn (trạng thái, mã nhân viên, tên, hiệu lực, tập số thẻ đang hoạt động, mặt đang hoạt động); khác `pushed_fingerprint` (hoặc chưa có) thì đẩy, giống thì bỏ qua. Máy mới chưa có dấu vân tay nào nên nhận toàn bộ |
| Chuỗi lệnh của một người cố định | `sync-planner::person_steps`. Hoạt động: `UpsertPerson`, `DeleteAllCards`, `UpsertCard` từng thẻ, rồi `UpsertFace` hoặc `DeleteFace`. Bị cấm hoặc ngưng: `DeletePerson`. Không có lệnh xóa nào chạy sau lệnh thêm của cùng khóa (máy khóa thẻ theo số thẻ, mặt theo mã nhân viên) |
| Lần đẩy dở không để lại dấu vân tay cũ | `PartyRepo::forget_pushed` bỏ `pushed_fingerprint` trước khi gửi lệnh đầu; chỉ khi xong cả chuỗi mới ghi dấu vân tay mới |
| Lệnh xuống máy đều là upsert hoặc xóa theo mã | làm lại nhiều lần không hại, nên thử lại an toàn |
| Lỗi thì lùi lịch, không mất | `terminal_sync`: `pending → failed` (tăng `attempts`, đặt `next_attempt_at`), quá số lần → `dead` cảnh báo |
| Hỗ trợ nhiều máy chấm công | khóa chính có `terminal_id` |

`terminal_sync` cũng là một FSM nhỏ có trigger chặn chuyển trạng thái sai (xem schema).

**Nâng cấp từ bản đồng bộ theo từng bản ghi:** migration `0006_sync_by_person.sql` xóa các dòng `kind = 'credential'` và đặt mọi dòng người về `pending` với dấu vân tay trống,
nên chu kỳ đầu tiên sau khi nâng cấp tự đẩy lại TOÀN BỘ người xuống mọi máy (sửa các máy đang lệch so với danh mục).

**Thêm kiểu nhận diện mới (ví dụ vân tay)** không cần loại dòng đồng bộ, luật thứ tự hay luật xóa riêng: thêm trường vào `station_core::TerminalPerson`, đưa vào phần băm
(`person_fingerprint`) và thêm một bước vào `person_steps`. Xem `crates/domain/sync-planner/README.md`.

**Ảnh mặt chưa có:** người có mặt đang hoạt động mà chưa có ảnh thì chưa đẩy được: để `pending`, không gửi lệnh nào cho người đó (không chặn người khác); ảnh về thì tự đẩy.

Lưu ý còn mở: **ảnh mặt** do cloud cấp (URL hoặc dữ liệu), adapter tải về rồi đẩy xuống máy bằng `FDSetUp`; ảnh được
thu nhỏ trước khi đẩy. **Vân tay:** máy hỗ trợ nhưng cách đẩy mẫu vân tay xuống qua ISAPI chưa kiểm chứng.

### 2.4. Cấu hình trạm lấy từ server (trụ, máy chấm công, cổng COM)

Triển khai đầu tiên: **3 trụ bơm**, mỗi trụ có **một cảm biến** (bộ số Montech, qua cổng COM) và **một máy chấm công** (IP tĩnh).
Cấu hình này **không nằm trong file cố định**: nó là dữ liệu danh mục lấy từ server, đi cùng luồng đồng bộ (mục 2.3), cùng
`version` và `cursor`. Hoạt ảnh: luồng 9 và 10 trong `docs/architecture.html`.

Cấu hình gồm **ba phần tách bạch**, mỗi phần một bảng, nối với nhau qua `pump_id`:

| Phần | Bảng | Nội dung |
|---|---|---|
| Thông tin trụ | `pump` | tên, ghi chú, bật hay tắt |
| Cảm biến | `sensor` | serial bộ số, cổng COM, tốc độ baud |
| Máy chấm công | `terminal` | IP, cổng, https, tên đăng nhập, mật khẩu |

Để kiểm tra bằng mắt: `SELECT * FROM station_config;` (mỗi trụ một dòng gồm trụ, cảm biến, máy chấm công, **không** có mật khẩu) và
`SELECT * FROM station_config_issues;` (rỗng là tốt: báo trụ thiếu cảm biến hoặc máy chấm công). COM trùng và IP trùng thì DB từ chối ngay (`UNIQUE`).

**Tài xế và xe KHÔNG gắn với trụ:** bơm ở trụ nào cũng được. Danh mục tài xế và xe đẩy xuống **cả ba máy chấm công như nhau**
(các dòng `terminal_sync` có đủ mọi `terminal_id`). Trụ chỉ được **ghi lại trong phiên** (`fuel_session.pump_id`,
`pump_name`) và trong `auth_log`, để **thống kê và chống thất thoát**, không phải để phân quyền.

| Quyết định | Cách làm |
|---|---|
| **Server là nơi DUY NHẤT sửa** | không có API sửa `pump`, `sensor`, `terminal` tại máy cục bộ; chỉ `PartyRepo.apply` (từ đồng bộ) được ghi các bảng này |
| **Cổng COM do người vận hành quy hoạch trên server, mỗi trụ một cổng riêng, cố định** | `sensor.com_port` (duy nhất) đi từ server xuống; máy cục bộ không tự dò. Đã chốt: **không kiểm tra lại serial** bộ số trả về, cố định theo cổng là đủ |
| **Mật khẩu máy chấm công server gửi kèm** | lưu ở `terminal.password`; chạy mạng LAN nên chấp nhận. Quy ước: **không bao giờ ghi ra log** và không đưa vào view |
| **Chưa có mạng ở lần chạy đầu** | không có gì để chạy thì chờ, thử lại theo backoff, ghi log rõ. Sau lần đầu thì dùng bản đã lưu |
| **Bật, tắt trụ** | `pump.enabled`; đổi thì task của trụ được bật hoặc dừng (xem dưới) |
| **Quan hệ một-một** | một trụ đúng một cảm biến và một máy chấm công (`sensor.pump_id`, `terminal.pump_id` duy nhất) |
| **Định danh trụ ổn định** | trụ định danh bằng `pump.id`, không phải serial bộ số: thay cảm biến (serial mới) thì trụ và lịch sử giữ nguyên |

**Kiểm tra dữ liệu server gửi về** (hàm thuần trong `topology-planner`, từ chối cả bản nếu sai, không áp nửa vời):
trụ thiếu cảm biến hoặc máy chấm công, serial cảm biến trùng, **hai trụ cùng một cổng COM**, hai trụ dùng chung một máy chấm công,
hai máy chấm công cùng địa chỉ, IP hoặc cổng sai định dạng, `com_port` rỗng. (Các mục trùng lặp cũng bị `UNIQUE` của DB chặn, hàm
thuần kiểm tra trước để từ chối cả bản với thông báo rõ ràng, thay vì để lỗi giữa giao dịch.)

**Áp thay đổi khi đang chạy** (so khớp mong muốn với đang chạy, `topology-planner` là hàm thuần, `edge-service` thực thi):

| Thay đổi từ server | Hành động | Điều kiện an toàn |
|---|---|---|
| thêm trụ | mở COM, nối máy chấm công, tạo task | không |
| tắt trụ (`enabled = 0`) hoặc xóa | **chờ trụ đã khóa** rồi mới dừng task, đóng COM, đóng luồng máy chấm công | **không dừng một trụ đang bơm giữa chừng** |
| đổi `com_port`, `baud` của cảm biến | dừng rồi mở lại task của trụ đó | chỉ khi đã khóa |
| đổi `host`, `port`, `password` của máy chấm công | nối lại `alertStream` và client quản trị của máy đó | chỉ khi trụ đó không có phiên đang chờ |
| thêm máy chấm công mới (hoặc trụ mới) | đẩy **toàn bộ** danh mục tài xế và xe xuống máy đó (không chỉ thay đổi mới) | không |

`sensor.serial` chỉ dùng để **đóng khung lệnh** gửi xuống bộ số. Hệ thống **không** kiểm tra lại serial bộ số trả về: cổng COM cố
định theo cấu hình là đủ (đã chốt). Hệ quả cần biết: nếu cấu hình gán nhầm COM giữa hai trụ thì không có chốt chặn nào khác, nên
cấu hình COM trên server cần được kiểm tra cẩn thận khi triển khai.

Kết quả áp cấu hình báo ngược lên server qua outbox (topic `topology.applied`, kèm version đã áp).

## 3. Luật hợp lệ (`access-policy`) sau khi bỏ hạn mức

`Directory.resolve` trả `Resolved` (người hoặc xe kèm thông tin credential), hoặc không tìm thấy, hoặc lỗi. `access-policy.check(Lookup, thời điểm)` trả `Accept(IdentifiedParty)` hoặc `Reject(lý do)`:

| Kết quả | Khi nào |
|---|---|
| `Accept` | tồn tại, `status = active`, nằm trong `valid_from`..`valid_to`, credential còn `active` |
| `Reject(Unknown)` | không tìm thấy mã số trong dữ liệu cục bộ |
| `Reject(WrongKind)` | **hiện không dùng**: DB đã chặn xe có mặt hoặc vân tay, và ô tài xế hay xe do `pairing-fsm` điền theo `kind` (xem mục 3.1) |
| `Reject(Blocked)` | `status = blocked` hoặc `inactive`, hoặc credential `revoked` |
| `Reject(Expired)` / `Reject(NotYetValid)` | ngoài khoảng nửa mở `[valid_from, valid_to)`: đúng `valid_to` đã hết hạn; ưu tiên: credential thu hồi, người bị cấm, `NotYetValid`, `Expired` |
| `Reject(DirectoryError)` | không đọc được dữ liệu (**từ chối, không cho qua**) |

**Không còn `OverLimit`** vì lượng xăng không giới hạn.

### 3.1. Ghép cặp theo vai trò
`pairing-fsm` cần đủ **một tài xế** (`kind = driver`, bằng mặt, vân tay hoặc thẻ) và **một xe** (`kind = vehicle`, bằng
thẻ), trong cửa sổ 60 giây. Ô được điền theo `Person.kind`, không theo cách xác thực. Vì vậy thẻ của tài xế vẫn dùng
được để xác thực tài xế, nhưng không được tính là xe.

## 4. Lượng xăng không giới hạn

- Không lưu hạn mức ở `party`, `fuel_session` hay luật.
- Khi mở khóa, `pump-fsm` vẫn phải gửi `0x03` (đặt lít) vì phần mềm hãng chuẩn bị bơm theo thứ tự `0x02 ON` rồi
  `0x03`. Giá trị gửi là **cấu hình hệ thống** `pump.max_limit_ml` (mặc định như demo: 500 000 ml = 500 L).
- Lưu ý: "không giới hạn" thực chất bị chặn bởi giá trị lớn nhất bộ số nhận. Bộ số thật từng báo lít cài đặt mặc định
  50 000 000 ml, còn phần mềm hãng giới hạn 0,1 đến 500 L. **Cần chốt** `pump.max_limit_ml` theo ý muốn.
- `sale.pumped_ml` vẫn ghi đầy đủ số lít thực tế để đối soát.

## 5. Outbox

### 5.1. Mục đích
Đảm bảo dữ liệu nghiệp vụ **không bao giờ mất** khi gửi đi nơi khác (cloud, báo cáo) mà vẫn không làm chậm hoặc làm
hỏng việc bơm khi mất mạng. Nguyên tắc: **ghi bản ghi nghiệp vụ và dòng outbox trong cùng một giao dịch SQLite**,
rồi một task riêng đọc outbox và gửi.

```text
Effect::Record(sale)
      │
      ▼  adapter-sqlite: BEGIN
      │    INSERT sale ...
      │    UPDATE fuel_session ...
      │    INSERT outbox (topic='sale.completed', idempotency_key='sale:1234:49', payload=...)
      │  COMMIT                         ← hoặc cả hai cùng có, hoặc không có gì
      ▼
 outbox relay (task riêng)  ── lấy dòng đến hạn ──▶ CloudSink.publish() ──▶ cloud
      │  thành công: status='sent', sent_at          lỗi: attempts+1, next_attempt_at = now + backoff
      └─ quá số lần thử: status='dead' (cảnh báo, không tự xóa)
```

### 5.2. Quy tắc
- **Ít nhất một lần (at-least-once):** có thể gửi trùng, nên phía nhận dùng `idempotency_key` để loại trùng.
- **Thứ tự:** relay gửi theo `id` tăng dần cho từng `topic` hoặc từng trụ (`pump_id`). Lỗi một dòng không được chặn mãi
  các dòng khác: dòng lỗi được lùi lịch (`backoff`), dòng sau vẫn đi.
- **Backoff:** tăng dần (ví dụ 5 s, 30 s, 2 phút, 10 phút, tối đa 1 giờ). Số lần tối đa cấu hình được.
- **Dọn dẹp:** dòng `sent` xóa sau N ngày (cấu hình). Dòng `dead` giữ lại đến khi người vận hành xử lý.
- **Mất điện:** không mất dữ liệu vì đã ghi bền trước khi gửi. Khởi động lại thì relay đọc tiếp các dòng `pending`.
- **Cô lập lỗi:** hỏng ở relay hoặc cloud không được ảnh hưởng vòng điều khiển cột bơm.

### 5.3. Sự kiện đưa vào outbox (đề xuất)

| Topic | Khi nào | Nội dung chính |
|---|---|---|
| `sale.completed` | bơm xong và lưu `sale` | sale, phiên, tài xế, xe (ảnh chụp) |
| `session.closed` | phiên kết thúc không có bơm (`timed_out`, `enable_failed`, `cancelled`) | lý do, thời điểm |
| `auth.rejected` | một lần xác thực bị từ chối (tùy chọn, có thể bật tắt) | method, mã số đã che bớt, lý do |
| `party.changed` | tài xế hoặc xe được thêm, sửa, thu hồi (chỉ khi cloud cần biết) | bản ghi mới |

### 5.4. Envelope gửi đi
```json
{ "id": "sale:1234:49", "topic": "sale.completed", "version": 1,
  "occurred_at": "2026-11-19T13:52:39+07:00", "station": "...", "payload": { } }
```
`version` để phía nhận xử lý khi ta đổi định dạng payload.

### 5.5. Port liên quan
`SalesStore.save(sale)` **tự ghi cả outbox trong cùng giao dịch** (adapter đảm bảo tính nguyên tử, lõi không cần biết).
Phần gửi đi tách thành hai port: `OutboxQueue` (đọc dòng đến hạn, đánh dấu đã gửi hoặc lỗi; adapter-sqlite cài) và
`CloudSink` (`publish(envelope)`; adapter HTTP cài, bản giả để test).

## 6. Auth log: ghi khi nào

Nguyên tắc: **ghi trước khi hành động** (write-ahead). Lỗi sau đó cũng không làm mất bằng chứng "ai đã được cho mở".
Mỗi dòng có hai mốc thời gian: `at_ms` (đồng hồ của ta) và `terminal_time` (đồng hồ của máy), vì hai đồng hồ có thể lệch.

| # | Mốc | `kind` | Ghi những gì |
|---|---|---|---|
| 1 | Một credential được tra cứu và có quyết định, **cả chấp nhận lẫn từ chối**, kể cả `Unknown` | `credential` | method, mã số, party (nếu có), `decision`, `reason`, event serial của máy |
| 2 | Có đủ tài xế và xe trong 60 giây | `pair_formed` | tài xế, xe, `session_id` |
| 3 | Hết 60 giây mà chưa đủ cặp | `pair_expired` | bên đã có (tài xế hoặc xe) |
| 4 | **Trước** khi gửi chuỗi lệnh mở khóa xuống bộ số | `unlock_requested` | `session_id`, pump |
| 5 | Bộ số xác nhận mở khóa | `unlock_ok` | `session_id` |
| 6 | Mở khóa thất bại hoặc phải hoàn nguyên | `unlock_failed` | `session_id`, lý do |

Quy tắc:
- **Chống ghi trùng:** `UNIQUE (terminal_id, terminal_serial)` cho dòng `credential`: nếu `alertStream` và truy vấn bù
  `AcsEvent` cùng đưa về một event thì chỉ ghi một lần.
- **Không lưu dữ liệu sinh trắc:** không lưu ảnh mặt, không lưu mẫu vân tay trong log. Chỉ lưu mã số và kết quả.
- **Chỉ thêm:** không có luồng nào sửa hoặc xóa dòng. Dọn dẹp theo thời hạn lưu (cấu hình), không theo nghiệp vụ.
- **Ghi lỗi cũng là ghi:** `Directory` lỗi thì ghi `reject` với `DirectoryError`.
- Dòng `credential` bị từ chối nhiều (người lạ đi ngang máy) có thể rất nhiều, nên cần thời hạn lưu ngắn hơn. Có thể cấu
  hình bỏ qua việc ghi `5/0x4C` (mặt không khớp) nếu quá ồn.

## 7. Ports mới và thay đổi so với kiến trúc đích

| Port | Việc | Adapter thật | Bản giả để test |
|---|---|---|---|
| `Directory` | tra `Credential` → `Person` hoặc `Unknown` | `adapter-sqlite` | `InMemoryDirectory` |
| `SalesStore` | lưu `sale` và ghi outbox trong **một** giao dịch | `adapter-sqlite` | `InMemoryStore` |
| `AuditLog` | thêm dòng `auth_log` | `adapter-sqlite` | `RecordingAuditLog` |
| `OutboxQueue` | lấy dòng đến hạn, đánh dấu đã gửi hoặc lỗi | `adapter-sqlite` | `InMemoryOutbox` |
| `CloudSink` | gửi envelope đi | `adapter-http` | `FakeCloudSink` |
| `MasterDataSource` | kéo thay đổi danh mục từ cloud kể từ cursor | `adapter-cloud-http` | `FakeMasterData` |
| `PartyRepo` | ghi danh mục cục bộ (áp thay đổi, cursor, trạng thái đồng bộ) | `adapter-sqlite` | `InMemoryRepo` |
| `TerminalAdmin` | thêm, sửa, xóa người, thẻ, ảnh mặt trên máy chấm công | `adapter-hikvision` | `FakeTerminalAdmin` |

Thay đổi: bỏ luật `OverLimit` khỏi `access-policy`; `Person` không còn trường hạn mức; thêm các port `AuditLog`,
`OutboxQueue`, `CloudSink`.

## 8. Điểm cần chốt

1. **Danh mục tài xế, xe, và cấu hình trạm:** đã chốt đồng bộ **xuống** từ server (mục 2.3, 2.4) và **không cho sửa tại máy
   cục bộ**, nên không có xung đột hai chiều: server luôn thắng theo `version`.
2. **Outbox đẩy đi đâu:** cloud nào, giao thức gì (HTTP, MQTT), cần xác thực ra sao?
3. **`pump.max_limit_ml`:** chốt giá trị cho "không giới hạn" (500 L như demo, hay lớn hơn).
4. **Hiệu lực** (`valid_from`, `valid_to`): có cần không, hay chỉ dùng `status`?
5. **Thời hạn lưu:** `auth_log`, `outbox` đã gửi, `sale` giữ bao lâu?
6. **Đăng ký vân tay lên máy chấm công:** máy hỗ trợ, nhưng cách thu vân tay và đẩy xuống qua ISAPI (hay thu trực tiếp
   trên máy) **chưa kiểm chứng**. Cần đọc mục `FingerPrint` trong tài liệu ISAPI trước khi thiết kế luồng đăng ký.
7. **Một tài xế đổi thẻ hoặc mất thẻ:** quy trình thu hồi thẻ cũ và cấp thẻ mới (schema đã hỗ trợ bằng `revoked`).
