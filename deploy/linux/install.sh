#!/usr/bin/env bash
# Cài, gỡ hoặc quay lại bản cũ của edge-service chạy như dịch vụ systemd.
#
# Bố cục cố định (dịch vụ, dev-console và script này cùng nhìn vào đây):
#   File chạy : /opt/fuel-station/edge-service      (bản trước giữ lại là edge-service.prev)
#   Cấu hình  : /etc/fuel-station/edge.conf         (640, root:fuelstation, có token nên không để ai đọc)
#   Dữ liệu   : /var/lib/fuel-station               (edge.db, edge.pid, stop.flag, sync.flag, service.log)
# Cập nhật phần mềm chỉ thay file chạy, KHÔNG đụng cấu hình và dữ liệu.
# Script này chỉ lo dịch vụ. Ứng dụng xem và hỗ trợ (dev-console) cài riêng bằng install-console.sh, ở thư mục khác.
#
# Dùng:
#   sudo ./install.sh install --exe ./edge-service --server-url https://server.example.com --station-id TRAM-01
#   sudo ./install.sh install --exe ./edge-service            # cập nhật file chạy, giữ nguyên cấu hình
#   sudo ./install.sh                                         # cài lần đầu có hỏi: server, mã trạm, khóa API, có cài dev-console không (mặc định có)
#   sudo ./install.sh rollback
#   sudo ./install.sh set-token                              # đặt hoặc đổi khóa API (khóa lấy từ trang admin)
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
console_choice=ask console_exe="" no_prompt=0
while [ $# -gt 0 ]; do
  case "$1" in
    --exe) exe_path=$2; shift 2 ;;
    --server-url) server_url=$2; shift 2 ;;
    --station-id) station_id=$2; shift 2 ;;
    --token) token=$2; shift 2 ;;
    --purge-data) purge=1; shift ;;
    --force-conf) force_conf=1; shift ;;
    --console) console_choice=$2; shift 2 ;;       # ask (mặc định, hỏi, chọn có), yes, no
    --console-exe) console_exe=$2; shift 2 ;;
    --no-prompt) no_prompt=1; shift ;;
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
  for c in "$exe_path" "$HERE/edge-service" "$HERE/../../edge-service" "$HERE/../../target/release/edge-service"; do
    [ -n "$c" ] && [ -f "$c" ] && { realpath "$c"; return; }
  done
  echo "Không tìm thấy edge-service mới. Truyền --exe <đường dẫn>." >&2; exit 1
}

# ---------- Hỏi người cài: cửa sổ (zenity) nếu có giao diện, không thì hỏi trong terminal ----------
use_gui() { [ "$no_prompt" -eq 0 ] && [ ! -t 0 ] && command -v zenity >/dev/null 2>&1 && { [ -n "${DISPLAY:-}" ] || [ -n "${WAYLAND_DISPLAY:-}" ]; }; }
use_tty() { [ "$no_prompt" -eq 0 ] && [ -t 0 ]; }

# Có cài dev-console không: mặc định CÓ.
ask_console() {
  want_console=1
  [ "$console_choice" = no ] && want_console=0
  [ "$console_choice" = ask ] || return 0
  if use_gui; then
    zenity --question --title="Cài đặt Fuel Station Edge" --text="Cài kèm Fuel Station Console (ứng dụng xem và hỗ trợ tại trạm)?" --ok-label="Có" --cancel-label="Không" || want_console=0
  elif use_tty; then
    local reply; read -rp "Cài kèm Fuel Station Console (xem và hỗ trợ tại trạm)? [Y/n] " reply
    case "$reply" in n|N|no|NO) want_console=0 ;; esac
  fi
}

# Hỏi các ô còn thiếu của edge.conf (chỉ khi cài lần đầu). Hủy cửa sổ thì thoát, chưa đổi gì.
ask_conf() {
  [ -f "$CONF" ] && [ "$force_conf" -eq 0 ] && return 0
  [ -n "$server_url" ] && [ -n "$station_id" ] && [ -n "$token" ] && return 0
  if use_gui; then
    local out
    out=$(zenity --forms --title="Cài đặt Fuel Station Edge" --text="Nhập thông tin của trạm. Khóa API do trang admin cấp (Trạng thái trạm & Đồng bộ)." \
      --add-entry="Địa chỉ server (ví dụ https://server.example.com)" --add-entry="Mã trạm (station_id)" --add-password="Khóa API của trạm" --separator="|") \
      || { echo "Đã hủy, không thay đổi gì."; exit 0; }
    IFS='|' read -r s_url s_id s_tok <<<"$out"
    [ -n "$server_url" ] || server_url=$s_url
    [ -n "$station_id" ] || station_id=$s_id
    [ -n "$token" ] || token=$s_tok
  elif use_tty; then
    [ -n "$server_url" ] || read -rp "Địa chỉ server (ví dụ https://server.example.com): " server_url
    [ -n "$station_id" ] || read -rp "Mã trạm (station_id): " station_id
    [ -n "$token" ] || { read -rsp "Khóa API của trạm: " token; echo; }
  fi
  token=$(printf '%s' "$token" | tr -d '[:space:]')
  [ -n "$server_url" ] && [ -n "$station_id" ] && [ -n "$token" ] || { echo "Cài lần đầu cần địa chỉ server, mã trạm và khóa API (--server-url, --station-id, EDGE_TOKEN, hoặc chạy có hỏi)." >&2; exit 1; }
}

# Cài kèm dev-console bằng install-console.sh (thư mục riêng, không đụng dịch vụ). Lỗi ở đây không làm hỏng việc cài dịch vụ.
install_console_if_wanted() {
  [ "${want_console:-1}" -eq 1 ] || { echo "Bỏ qua Fuel Station Console (cài sau bằng install-console.sh)."; return 0; }
  local ce="" c
  for c in "$console_exe" "$HERE/dev-console" "$HERE/../../dev-console"; do [ -n "$c" ] && [ -f "$c" ] && { ce=$(realpath "$c"); break; }; done
  if [ ! -f "$HERE/install-console.sh" ] || [ -z "$ce" ]; then
    echo "Không tìm thấy dev-console hoặc install-console.sh cạnh script: bỏ qua Fuel Station Console. Cài sau: sudo ./install-console.sh install --exe <đường dẫn>" >&2
    return 0
  fi
  bash "$HERE/install-console.sh" install --exe "$ce" --close-running || echo "Không cài được Fuel Station Console (dịch vụ vẫn đã cài xong)." >&2
}

write_conf() {
  if [ -f "$CONF" ] && [ "$force_conf" -eq 0 ]; then
    echo "Giữ nguyên $CONF (dùng --force-conf nếu muốn ghi đè)."; return
  fi
  [ -n "$server_url" ] && [ -n "$station_id" ] || { echo "Cài lần đầu cần --server-url và --station-id." >&2; exit 1; }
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
  # Hỏi mọi thứ còn thiếu TRƯỚC khi đụng vào máy: thông tin trạm khi cài lần đầu, và có cài dev-console không (mặc định có)
  ask_conf
  ask_console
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
  install_console_if_wanted
}

# Đặt hoặc ghi đè khóa API trong edge.conf rồi khởi động lại dịch vụ (khóa lấy từ trang Trạng thái trạm trên admin).
# Khóa đọc từ EDGE_TOKEN hoặc được hỏi (không hiện ra màn hình); không nhận trên dòng lệnh để khỏi lọt vào lịch sử lệnh.
do_set_token() {
  [ -f "$CONF" ] || { echo "Chưa có $CONF. Hãy cài trước: $0 install ..." >&2; exit 1; }
  if [ -z "$token" ]; then
    if use_gui; then token=$(zenity --password --title="Đặt khóa API" --text="Dán khóa API mới của trạm (lấy từ trang Trạng thái trạm trên admin)") || exit 0
    else read -rsp "Khóa API mới của trạm: " token; echo; fi
  fi
  token=$(printf '%s' "$token" | tr -d '[:space:]')
  [ -n "$token" ] || { echo "Thiếu khóa." >&2; exit 1; }
  case "$token" in edge_*) ;; *) echo "Cảnh báo: khóa do admin cấp có dạng edge_..., hãy kiểm tra lại đã dán đúng." >&2 ;; esac
  local tmp; tmp=$(mktemp)
  # Chỉ thay đúng dòng token (hoặc thêm vào cuối nếu chưa có), giữ nguyên các dòng khác
  NEW_TOKEN="$token" awk '
    /^[[:space:]]*token[[:space:]]*=/ { if (!done) { print "token = " ENVIRON["NEW_TOKEN"]; done = 1 } next }
    { print }
    END { if (!done) print "token = " ENVIRON["NEW_TOKEN"] }
  ' "$CONF" >"$tmp"
  cat "$tmp" >"$CONF"   # ghi đè nội dung tại chỗ để giữ nguyên chủ sở hữu và quyền (640 root:$USER_NAME)
  rm -f "$tmp"
  echo "Đã cập nhật token trong $CONF."
  if unit_exists; then
    systemctl restart "$SERVICE"
    start_service
    echo "Đã khởi động lại dịch vụ. Xem trang Trạng thái trạm trên admin: trạm báo Online là xong."
  else
    echo "Chưa có dịch vụ $SERVICE; hãy khởi động edge-service để dùng khóa mới."
  fi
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
  set-token) do_set_token ;;
  uninstall) do_uninstall ;;
  *) echo "Dùng: $0 install|rollback|set-token|uninstall" >&2; exit 2 ;;
esac
