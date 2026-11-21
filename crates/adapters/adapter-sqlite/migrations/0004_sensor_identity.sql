-- Cảm biến nhận diện theo (cổng COM, serial) thay vì chỉ serial: nhiều bộ số có thể cùng serial (mặc định 1234)
-- khi mỗi bộ ở một cổng COM riêng. Cổng COM đã UNIQUE nên cặp (COM, serial) tự duy nhất;
-- khóa chính chuyển sang pump_id (một trụ đúng một cảm biến).
-- Lần bơm nhận diện theo (trụ, số thứ tự) thay vì (serial, số thứ tự).

DROP VIEW station_config_issues;
DROP VIEW station_config;

CREATE TABLE sensor_new (
  pump_id    INTEGER PRIMARY KEY REFERENCES pump (id),   -- một trụ một cảm biến
  serial     INTEGER NOT NULL,                           -- địa chỉ RS-485 của bộ số, có thể trùng giữa các trụ
  com_port   TEXT NOT NULL UNIQUE,                       -- mỗi trụ một cổng COM RIÊNG
  baud       INTEGER NOT NULL DEFAULT 9600,
  cloud_id   TEXT UNIQUE,
  version    INTEGER NOT NULL DEFAULT 0,
  updated_at INTEGER NOT NULL
);
INSERT INTO sensor_new (pump_id, serial, com_port, baud, cloud_id, version, updated_at)
  SELECT pump_id, serial, com_port, baud, cloud_id, version, updated_at FROM sensor;
DROP TABLE sensor;
ALTER TABLE sensor_new RENAME TO sensor;

CREATE TABLE sale_new (
  id           INTEGER PRIMARY KEY,
  session_id   INTEGER NOT NULL UNIQUE REFERENCES fuel_session(id),
  pump_id      INTEGER NOT NULL,            -- trụ đã bán lượt này
  sensor_serial INTEGER NOT NULL,           -- serial bộ số (chỉ để đối soát)
  seq          INTEGER NOT NULL,            -- số thứ tự lần bơm do bộ số báo
  pumped_ml    INTEGER NOT NULL,
  cost_raw     INTEGER,
  price_raw    INTEGER,
  total_ml     INTEGER,
  total_cash_raw INTEGER,
  raw_hex      TEXT,
  started_at   INTEGER, finished_at INTEGER,
  driver_name  TEXT NOT NULL, vehicle_name TEXT NOT NULL, plate TEXT,
  UNIQUE (pump_id, seq)                     -- chống ghi trùng cùng một lần bơm của cùng một trụ
);
INSERT INTO sale_new (id, session_id, pump_id, sensor_serial, seq, pumped_ml, cost_raw, price_raw, total_ml,
                      total_cash_raw, raw_hex, started_at, finished_at, driver_name, vehicle_name, plate)
  SELECT s.id, s.session_id, f.pump_id, s.sensor_serial, s.seq, s.pumped_ml, s.cost_raw, s.price_raw, s.total_ml,
         s.total_cash_raw, s.raw_hex, s.started_at, s.finished_at, s.driver_name, s.vehicle_name, s.plate
  FROM sale s JOIN fuel_session f ON f.id = s.session_id;
DROP TABLE sale;
ALTER TABLE sale_new RENAME TO sale;

CREATE VIEW station_config AS
SELECT p.id AS pump_id, p.name AS pump_name, p.enabled,
       s.serial AS sensor_serial, s.com_port, s.baud,
       t.id AS terminal_id, t.host, t.port, t.https
FROM pump p
LEFT JOIN sensor s   ON s.pump_id = p.id
LEFT JOIN terminal t ON t.pump_id = p.id;

CREATE VIEW station_config_issues AS
SELECT p.id AS pump_id, 'trụ chưa có cảm biến' AS issue FROM pump p
 WHERE NOT EXISTS (SELECT 1 FROM sensor s WHERE s.pump_id = p.id)
UNION ALL
SELECT p.id, 'trụ chưa có máy chấm công' FROM pump p
 WHERE NOT EXISTS (SELECT 1 FROM terminal t WHERE t.pump_id = p.id);
