-- Xe có được phép đổ ở cửa hàng này không (cloud đồng bộ xuống). Mặc định 1: dữ liệu cũ và tài xế không bị chặn.
ALTER TABLE party ADD COLUMN allowed_here INTEGER NOT NULL DEFAULT 1 CHECK (allowed_here IN (0, 1));
