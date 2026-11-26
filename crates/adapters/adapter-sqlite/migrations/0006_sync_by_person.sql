-- Đồng bộ xuống máy chấm công theo từng NGƯỜI, so bằng dấu vân tay trạng thái mong muốn (xem crates/domain/sync-planner/README.md).
--
-- Trước: mỗi người, thẻ, mặt có một dòng terminal_sync riêng, đẩy theo chênh lệch pushed_version. Các lệnh "thêm" và "xóa" của những bản ghi khác nhau
-- va nhau trên cùng khóa của máy (số thẻ, mã nhân viên) nên máy có thể lệch so với danh mục.
-- Sau: chỉ còn dòng kind = 'party' (một dòng mỗi cặp máy và người). Cột mới pushed_fingerprint ghi dấu vân tay của trạng thái đã đẩy thành công;
-- trống nghĩa là máy chưa từng nhận hoặc cần đẩy đủ.
-- Cột desired_version nay là "thế hệ" của dòng (tăng mỗi lần người hoặc credential của người đổi); pushed_version là thế hệ đã đẩy.
ALTER TABLE terminal_sync ADD COLUMN pushed_fingerprint TEXT;

-- Thẻ và mặt không còn dòng riêng.
DELETE FROM terminal_sync WHERE kind = 'credential';

-- Đặt mọi dòng người về pending với dấu vân tay trống: chu kỳ đầu tiên sau khi nâng cấp tự đẩy lại TOÀN BỘ người xuống mọi máy (sửa các máy đang lệch).
-- Đường đi về pending của mọi trạng thái (synced, failed, dead) đều được trigger trg_terminal_sync_guard cho phép.
UPDATE terminal_sync
   SET state = 'pending', pushed_fingerprint = NULL, pushed_version = 0,
       attempts = 0, next_attempt_at = 0, last_error = NULL;
