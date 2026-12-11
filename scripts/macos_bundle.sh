#!/bin/bash
# Đóng gói PieWheel.app (universal arm64 + x86_64), ký ad-hoc, nén zip.
# Dùng: scripts/macos_bundle.sh <phiên bản> <thư mục ra>
set -euo pipefail
VER="${1:-0.0.0}"
OUT="${2:-dist}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

# --features mac-helper: build thêm piewheel-hotkey (helper nghe phím cho chế độ ẩn icon).
cargo build --release --features mac-helper --target aarch64-apple-darwin
cargo build --release --features mac-helper --target x86_64-apple-darwin

APP="$OUT/PieWheel.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
lipo -create \
  target/aarch64-apple-darwin/release/piewheel \
  target/x86_64-apple-darwin/release/piewheel \
  -output "$APP/Contents/MacOS/piewheel"
lipo -create \
  target/aarch64-apple-darwin/release/piewheel-hotkey \
  target/x86_64-apple-darwin/release/piewheel-hotkey \
  -output "$APP/Contents/MacOS/piewheel-hotkey"

# Icon: app tự vẽ iconset (cùng hình với icon Windows) → iconutil.
ICONSET="$OUT/PieWheel.iconset"
rm -rf "$ICONSET"
"$APP/Contents/MacOS/piewheel" --write-iconset="$ICONSET"
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/PieWheel.icns"
rm -rf "$ICONSET"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>PieWheel</string>
  <key>CFBundleDisplayName</key><string>PieWheel</string>
  <key>CFBundleIdentifier</key><string>io.github.piewheel</string>
  <key>CFBundleExecutable</key><string>piewheel</string>
  <key>CFBundleIconFile</key><string>PieWheel</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VER}</string>
  <key>CFBundleVersion</key><string>${VER}</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSAppleEventsUsageDescription</key>
  <string>PieWheel đọc link tab trình duyệt và đường dẫn trong Finder khi bạn chọn cánh 6h. · PieWheel reads the browser tab URL and Finder selection for the 6 o'clock petal.</string>
</dict>
</plist>
PLIST

codesign --force --deep --sign - "$APP"
codesign --verify --verbose "$APP"
( cd "$OUT" && ditto -c -k --keepParent PieWheel.app "PieWheel-macOS-v${VER}-universal.zip" )
echo "Đã tạo $OUT/PieWheel-macOS-v${VER}-universal.zip"
