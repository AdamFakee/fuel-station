-- Số lần server yêu cầu đẩy lại toàn bộ người xuống máy chấm công mà trạm đã nhận. Số từ server tăng thì đẩy lại.
ALTER TABLE terminal ADD COLUMN resync_seq INTEGER NOT NULL DEFAULT 0;
