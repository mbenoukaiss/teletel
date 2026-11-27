#!/usr/bin/env bash
# Packages the emulator as a macOS application, which is the only way the
# system shows an icon for it: macOS ignores the icon a window carries and
# takes the one of the bundle.
#
#     ./scripts/bundle-macos.sh
#     open "target/Minitel Emulator.app"
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
app="$root/target/Minitel Emulator.app"
iconset="$root/minitel-emulator/assets/icon.iconset"

cargo build --release -p minitel-emulator --manifest-path "$root/Cargo.toml"

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

cp "$root/target/release/minitel-emulator" "$app/Contents/MacOS/"
cp -R "$root/minitel-emulator/assets" "$app/Contents/MacOS/assets"
iconutil --convert icns --output "$app/Contents/Resources/icon.icns" "$iconset"

cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>Minitel Emulator</string>
    <key>CFBundleDisplayName</key>
    <string>Minitel Emulator</string>
    <key>CFBundleExecutable</key>
    <string>minitel-emulator</string>
    <key>CFBundleIdentifier</key>
    <string>fr.teletel.minitel-emulator</string>
    <key>CFBundleIconFile</key>
    <string>icon</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>0.1.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST

echo "built $app"
