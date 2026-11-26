-- Bỏ khái niệm "xe có được phép đổ ở cửa hàng này": xe là dữ liệu cấp công ty, đổ được ở mọi trạm.
-- Cột `allowed_here` (thêm ở 0003) không còn ai đọc hay ghi. Không sửa 0003 vì DB đã phát hành.
ALTER TABLE party DROP COLUMN allowed_here;
