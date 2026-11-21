-- Schema khởi tạo. Chép từ docs/07-local-data.md (đã chạy thử trên SQLite).
-- Sửa schema thì thêm file migration MỚI (0002_...), không sửa file này sau khi đã triển khai.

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
  serial     INTEGER PRIMARY KEY,          -- serial bộ số: dùng để đóng khung lệnh RS-485. KHÔNG kiểm tra lại với thiết bị
  pump_id    INTEGER NOT NULL UNIQUE REFERENCES pump (id),     -- một trụ một cảm biến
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
  UNIQUE (sensor_serial, seq)               -- chống ghi trùng cùng một lần bơm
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
  reason       TEXT,                                                 -- Unknown, WrongKind, Blocked, Expired, NotYetValid, DirectoryError, NotAllowedHere
  session_id   INTEGER REFERENCES fuel_session(id),
  detail       TEXT                                                  -- JSON, thông tin thêm
);
CREATE UNIQUE INDEX ux_auth_terminal_event ON auth_log (terminal_id, terminal_serial)
  WHERE kind = 'credential' AND terminal_serial IS NOT NULL;         -- cùng một event không ghi hai lần
CREATE INDEX ix_auth_at ON auth_log (at_ms);

-- Hộp thư đi: xem mục 5
CREATE TABLE outbox (
  id              INTEGER PRIMARY KEY,                -- thứ tự gửi
  idempotency_key TEXT NOT NULL UNIQUE,               -- vd "sale:1234:49" để phía nhận chống trùng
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
CREATE TABLE terminal_sync (             -- mỗi bản ghi cần có trên một máy chấm công
  terminal_id     TEXT    NOT NULL REFERENCES terminal (id),
  kind            TEXT    NOT NULL CHECK (kind IN ('party','credential')),
  ref_id          INTEGER NOT NULL,      -- party.id hoặc credential.id
  desired_version INTEGER NOT NULL,      -- version mong muốn (từ danh mục cục bộ)
  pushed_version  INTEGER NOT NULL DEFAULT 0,
  state           TEXT    NOT NULL DEFAULT 'pending' CHECK (state IN ('pending','synced','failed','dead')),
  attempts        INTEGER NOT NULL DEFAULT 0,
  next_attempt_at INTEGER NOT NULL DEFAULT 0,
  last_error      TEXT,
  updated_at      INTEGER NOT NULL,
  PRIMARY KEY (terminal_id, kind, ref_id),
  CHECK (state <> 'synced' OR pushed_version >= desired_version)   -- "đã đồng bộ" thì phải đã đẩy đủ version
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
