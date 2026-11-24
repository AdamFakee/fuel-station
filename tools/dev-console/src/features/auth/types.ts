/** Hồ sơ hiển thị của người đang đăng nhập (không có token, token chỉ nằm trong Rust). */
export interface AuthProfile {
  full_name: string;
  username: string;
  role_name: string;
  role_code: string;
  tenant_name: string;
  server: string;
}
