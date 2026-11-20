-- Ảnh mặt của credential `face`, do server cấp (URL hoặc dữ liệu). Được đẩy xuống máy chấm công bằng FDSetUp.
-- Đúng một trong hai: url hoặc data.
CREATE TABLE face_image (
  credential_id INTEGER PRIMARY KEY REFERENCES credential (id),
  url           TEXT,
  data          BLOB,
  version       INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL,           -- epoch giây
  CHECK ((url IS NULL) <> (data IS NULL))
);
