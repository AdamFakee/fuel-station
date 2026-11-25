#!/usr/bin/env bash
# Cài, gỡ hoặc quay lại bản cũ của dev-console (ứng dụng xem và hỗ trợ tại trạm). TÁCH RIÊNG với dịch vụ edge-service.
#
# Bố cục (khác thư mục của dịch vụ, nên cập nhật bên này KHÔNG đụng tới dịch vụ và ngược lại):
#   File chạy : /opt/fuel-station-console/dev-console   (bản trước giữ lại là dev-console.prev)
#   Lối tắt   : /usr/local/bin/fuel-station-console và mục "Fuel Station Console" trong menu ứng dụng
# Script này không dừng, không khởi động lại, không sửa dịch vụ fuel-station-edge, edge.conf hay dữ liệu.
# Dev-console tự tìm /etc/fuel-station/edge.conf; người dùng cần thuộc nhóm fuelstation (xem README).
# Cần sẵn thư viện đồ họa của Tauri trên máy (webkit2gtk 4.1, GTK 3) và một phiên desktop.
#
# Dùng:
#   sudo ./install-console.sh install --exe ./dev-console    # cài hoặc cập nhật
#   sudo ./install-console.sh rollback
#   sudo ./install-console.sh uninstall
set -euo pipefail

APP_DIR=/opt/fuel-station-console
EXE=$APP_DIR/dev-console
LINK=/usr/local/bin/fuel-station-console
DESKTOP=/usr/share/applications/fuel-station-console.desktop
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

action=${1:-install}
[ $# -gt 0 ] && shift || true
exe_path="" close_running=0
while [ $# -gt 0 ]; do
  case "$1" in
    --exe) exe_path=$2; shift 2 ;;
    --close-running) close_running=1; shift ;;
    *) echo "Tham số lạ: $1" >&2; exit 2 ;;
  esac
done

[ "$(id -u)" -eq 0 ] || { echo "Hãy chạy bằng sudo/root." >&2; exit 1; }

assert_not_running() {
  if pgrep -x dev-console >/dev/null 2>&1; then
    if [ "$close_running" -eq 1 ]; then pkill -x dev-console || true; sleep 1
    else echo "dev-console đang mở. Hãy đóng nó trước (hoặc thêm --close-running). Dịch vụ edge-service không bị ảnh hưởng." >&2; exit 1; fi
  fi
}

resolve_exe() {
  for c in "$exe_path" "$HERE/dev-console" "$HERE/../../dev-console" "$HERE/../../tools/dev-console/src-tauri/target/release/dev-console" "$HERE/../../target/release/dev-console"; do
    [ -n "$c" ] && [ -f "$c" ] && { realpath "$c"; return; }
  done
  echo "Không tìm thấy dev-console mới. Truyền --exe <đường dẫn>." >&2; exit 1
}

do_install() {
  local new; new=$(resolve_exe)
  assert_not_running
  install -d -m 755 "$APP_DIR"
  if [ -f "$EXE" ]; then cp -f "$EXE" "$EXE.prev"; echo "Giữ bản cũ làm $EXE.prev"; fi
  install -m 755 "$new" "$EXE"
  ln -sf "$EXE" "$LINK"
  if [ -d "$(dirname "$DESKTOP")" ]; then
    cat >"$DESKTOP" <<EOF
[Desktop Entry]
Type=Application
Name=Fuel Station Console
Comment=Xem và hỗ trợ tại trạm
Exec=$EXE
Terminal=false
Categories=Utility;
EOF
  fi
  echo "Đã cài dev-console vào $APP_DIR. Dịch vụ edge-service không bị dừng hay thay đổi."
  echo "Cho kỹ thuật viên dùng: sudo usermod -aG fuelstation <tên-người-dùng> (đăng nhập lại để có hiệu lực)"
}

do_rollback() {
  [ -f "$EXE.prev" ] || { echo "Không có bản cũ ($EXE.prev) để quay lại." >&2; exit 1; }
  assert_not_running
  mv -f "$EXE" "$EXE.swap"; mv -f "$EXE.prev" "$EXE"; mv -f "$EXE.swap" "$EXE.prev"
  echo "Đã quay lại bản cũ (bản vừa gỡ được giữ làm .prev, chạy lại lệnh này để đi tới)."
}

do_uninstall() {
  assert_not_running
  rm -f "$LINK" "$DESKTOP"
  rm -rf "$APP_DIR"
  echo "Đã gỡ dev-console. Dịch vụ, cấu hình và dữ liệu không bị ảnh hưởng."
}

case "$action" in
  install) do_install ;;
  rollback) do_rollback ;;
  uninstall) do_uninstall ;;
  *) echo "Dùng: $0 install|rollback|uninstall" >&2; exit 2 ;;
esac
