#!/usr/bin/env bash
# Cài, gỡ hoặc quay lại bản cũ của edge-service chạy như dịch vụ systemd.
#
# Bố cục cố định (dịch vụ, dev-console và script này cùng nhìn vào đây):
#   File chạy : /opt/fuel-station/edge-service      (bản trước giữ lại là edge-service.prev)
#   Cấu hình  : /etc/fuel-station/edge.conf         (640, root:fuelstation, có token nên không để ai đọc)
#   Dữ liệu   : /var/lib/fuel-station               (edge.db, edge.pid, stop.flag, sync.flag, service.log)
# Cập nhật phần mềm chỉ thay file chạy, KHÔNG đụng cấu hình và dữ liệu.
#
# Dùng:
#   sudo ./install.sh install --exe ./edge-service --server-url https://server.example.com --station-id TRAM-01
#   sudo ./install.sh install --exe ./edge-service            # cập nhật file chạy, giữ nguyên cấu hình
#   sudo ./install.sh rollback
#   sudo ./install.sh uninstall [--purge-data]
# Token: biến môi trường EDGE_TOKEN hoặc --token, không có thì hỏi (không lưu vào lịch sử lệnh).
set -euo pipefail

SERVICE=fuel-station-edge
USER_NAME=fuelstation
BIN_DIR=/opt/fuel-station
CONF_DIR=/etc/fuel-station
CONF=$CONF_DIR/edge.conf
DATA_DIR=/var/lib/fuel-station
EXE=$BIN_DIR/edge-service
UNIT=/etc/systemd/system/$SERVICE.service
POLKIT=/etc/polkit-1/rules.d/50-fuel-station.rules
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

action=${1:-install}
[ $# -gt 0 ] && shift || true
exe_path="" server_url="" station_id="" token="${EDGE_TOKEN:-}" purge=0 force_conf=0
while [ $# -gt 0 ]; do
  case "$1" in
    --exe) exe_path=$2; shift 2 ;;
    --server-url) server_url=$2; shift 2 ;;
    --station-id) station_id=$2; shift 2 ;;
    --token) token=$2; shift 2 ;;
    --purge-data) purge=1; shift ;;
    --force-conf) force_conf=1; shift ;;
    *) echo "Tham số lạ: $1" >&2; exit 2 ;;
  esac
done

[ "$(id -u)" -eq 0 ] || { echo "Hãy chạy bằng sudo/root." >&2; exit 1; }
command -v systemctl >/dev/null || { echo "Máy này không có systemd." >&2; exit 1; }

unit_exists() { systemctl cat "$SERVICE.service" >/dev/null 2>&1; }

stop_service() {
  if unit_exists && systemctl is-active --quiet "$SERVICE"; then
    echo "Đang dừng dịch vụ (chờ khóa van các trụ)..."
    systemctl stop "$SERVICE"
  fi
}

start_service() {
  systemctl start "$SERVICE"
  for _ in $(seq 1 30); do
    if [ -f "$DATA_DIR/edge.pid" ]; then echo "Dịch vụ đã chạy (PID $(cat "$DATA_DIR/edge.pid"))."; return; fi
    sleep 0.5
  done
  echo "Đã gửi lệnh bật nhưng chưa thấy edge.pid, xem: journalctl -u $SERVICE hoặc $DATA_DIR/service.log" >&2
}

resolve_exe() {
  for c in "$exe_path" "$HERE/edge-service" "$HERE/../../target/release/edge-service"; do
    [ -n "$c" ] && [ -f "$c" ] && { realpath "$c"; return; }
  done
  echo "Không tìm thấy edge-service mới. Truyền --exe <đường dẫn>." >&2; exit 1
}

write_conf() {
  if [ -f "$CONF" ] && [ "$force_conf" -eq 0 ]; then
    echo "Giữ nguyên $CONF (dùng --force-conf nếu muốn ghi đè)."; return
  fi
  [ -n "$server_url" ] && [ -n "$station_id" ] || { echo "Cài lần đầu cần --server-url và --station-id." >&2; exit 1; }
  if [ -z "$token" ]; then read -rsp "Khóa API của trạm (token): " token; echo; fi
  [ -n "$token" ] || { echo "Thiếu token." >&2; exit 1; }
  install -d -m 755 "$CONF_DIR"
  umask 027
  cat >"$CONF" <<EOF
# edge.conf (tạo bởi deploy/linux/install.sh). Không đưa tệp này vào git.
server_url = $server_url
station_id = $station_id
token = $token
data_dir = $DATA_DIR
cloud = http
utc_offset_min = 420
EOF
  chown root:$USER_NAME "$CONF"; chmod 640 "$CONF"
  echo "Đã tạo $CONF (640, root:$USER_NAME)."
}

do_install() {
  local new; new=$(resolve_exe)
  # Người dùng hệ thống không đăng nhập được; thêm vào nhóm dialout để mở cổng COM (/dev/ttyUSB*, /dev/ttyS*)
  getent group $USER_NAME >/dev/null || groupadd --system $USER_NAME
  id -u $USER_NAME >/dev/null 2>&1 || useradd --system --gid $USER_NAME --home-dir $DATA_DIR --shell /usr/sbin/nologin $USER_NAME
  getent group dialout >/dev/null && usermod -aG dialout $USER_NAME
  # Thư mục dữ liệu cho nhóm fuelstation ghi (kỹ thuật viên thuộc nhóm này để dev-console tạo được stop.flag, sync.flag)
  install -d -m 755 "$BIN_DIR"
  install -d -m 2770 -o $USER_NAME -g $USER_NAME "$DATA_DIR"
  stop_service
  if [ -f "$EXE" ]; then cp -f "$EXE" "$EXE.prev"; echo "Giữ bản cũ làm $EXE.prev"; fi
  install -m 755 "$new" "$EXE"
  write_conf
  sed -e "s|@USER@|$USER_NAME|g" -e "s|@EXE@|$EXE|g" -e "s|@CONF@|$CONF|g" -e "s|@DATA@|$DATA_DIR|g" \
    "$HERE/$SERVICE.service" >"$UNIT"
  if [ -d "$(dirname "$POLKIT")" ]; then
    # Cho nhóm fuelstation bật/dừng đúng dịch vụ này (dev-console cần khi bấm Bật dịch vụ), không cần sudo
    install -m 644 "$HERE/50-fuel-station.rules" "$POLKIT"
  fi
  systemctl daemon-reload
  systemctl enable "$SERVICE" >/dev/null
  start_service
  echo "Xong. Cấu hình: $CONF | Dữ liệu: $DATA_DIR | Quay lại bản cũ: sudo $0 rollback"
  echo "Cho kỹ thuật viên dùng dev-console: sudo usermod -aG $USER_NAME <tên-người-dùng> (đăng nhập lại để có hiệu lực)"
}

do_rollback() {
  [ -f "$EXE.prev" ] || { echo "Không có bản cũ ($EXE.prev) để quay lại." >&2; exit 1; }
  stop_service
  mv -f "$EXE" "$EXE.swap"; mv -f "$EXE.prev" "$EXE"; mv -f "$EXE.swap" "$EXE.prev"
  start_service
  echo "Đã quay lại bản cũ (bản vừa gỡ được giữ làm .prev, chạy lại lệnh này để đi tới)."
}

do_uninstall() {
  stop_service
  if unit_exists; then systemctl disable "$SERVICE" >/dev/null 2>&1 || true; fi
  rm -f "$UNIT" "$POLKIT" "$EXE" "$EXE.prev"
  systemctl daemon-reload
  if [ "$purge" -eq 1 ]; then
    rm -rf "$CONF_DIR" "$DATA_DIR"
    echo "Đã gỡ dịch vụ và XÓA cấu hình, dữ liệu."
  else
    echo "Đã gỡ dịch vụ. Giữ lại cấu hình ($CONF_DIR) và dữ liệu ($DATA_DIR); thêm --purge-data nếu muốn xóa."
  fi
}

case "$action" in
  install) do_install ;;
  rollback) do_rollback ;;
  uninstall) do_uninstall ;;
  *) echo "Dùng: $0 install|rollback|uninstall" >&2; exit 2 ;;
esac
