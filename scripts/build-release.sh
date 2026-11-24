#!/usr/bin/env bash
# Build edge-service (Rust) và dev-console (Tauri) bản release trên máy LINUX, gom thành gói cài đặt.
#
# Kết quả ở dist/fuel-station-package/ (và file .tar.gz cạnh đó), đúng bố cục mà hướng dẫn triển khai mô tả:
#   edge-service, dev-console, deploy/linux/*.sh, deploy/edge.conf.example, docs/huong-dan-trien-khai.html
# Chép cả thư mục lên mini server rồi chạy: sudo ./deploy/linux/install.sh install --exe ./edge-service
#
# Cần trên máy build: Rust (rustup), Node.js 20 trở lên, và thư viện của Tauri:
#   Debian/Ubuntu: sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libsoup-3.0-dev libudev-dev pkg-config build-essential
# (libudev cần cho cổng COM). Dùng --skip-console nếu chỉ cần dịch vụ.
set -euo pipefail

skip_console=0
[ "${1:-}" = "--skip-console" ] && skip_console=1

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PKG="$ROOT/dist/fuel-station-package"

echo "==> Build edge-service (Rust, release)"
(cd "$ROOT" && cargo build --release -p edge-service)

if [ "$skip_console" -eq 0 ]; then
  echo "==> Cài thư viện giao diện dev-console (npm install)"
  (cd "$ROOT/tools/dev-console" && npm install --no-audit --no-fund)
  echo "==> Build dev-console (Tauri, release)"
  (cd "$ROOT/tools/dev-console" && npx tauri build)
fi

echo "==> Gom gói cài đặt"
rm -rf "$PKG"
mkdir -p "$PKG/deploy/linux" "$PKG/docs"
install -m 755 "$ROOT/target/release/edge-service" "$PKG/edge-service"
[ "$skip_console" -eq 0 ] && install -m 755 "$ROOT/tools/dev-console/src-tauri/target/release/dev-console" "$PKG/dev-console"
install -m 755 "$ROOT"/deploy/linux/*.sh "$PKG/deploy/linux/"
install -m 644 "$ROOT"/deploy/linux/fuel-station-edge.service "$ROOT"/deploy/linux/50-fuel-station.rules "$PKG/deploy/linux/"
install -m 644 "$ROOT/deploy/edge.conf.example" "$ROOT/deploy/README.md" "$PKG/deploy/"
install -m 644 "$ROOT/docs/huong-dan-trien-khai.html" "$PKG/docs/"

tar -C "$ROOT/dist" -czf "$ROOT/dist/fuel-station-package.tar.gz" fuel-station-package
echo
echo "Xong. Gói cài đặt: $PKG"
echo "File nén: $ROOT/dist/fuel-station-package.tar.gz"
find "$PKG" -type f -printf '  %8s  %P\n'
