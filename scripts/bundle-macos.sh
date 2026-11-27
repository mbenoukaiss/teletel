#!/usr/bin/env bash
# Packages the emulator as a macOS application. macOS ignores the icon a
# window carries and names a loose executable after its file, so the bundle is
# the only way to get the icon and the name right.
#
#     ./scripts/bundle-macos.sh            # debug build, a few seconds
#     ./scripts/bundle-macos.sh --release  # optimised build
#     open "target/Minitel Emulator.app"
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
app="$root/target/Minitel Emulator.app"
iconset="$root/minitel-emulator/assets/icon.iconset"

profile="debug"
if [ "${1:-}" = "--release" ]; then
    profile="release"
fi

if [ "$profile" = "release" ]; then
    cargo build --release -p minitel-emulator --manifest-path "$root/Cargo.toml"
else
    cargo build -p minitel-emulator --manifest-path "$root/Cargo.toml"
fi

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

cp "$root/target/$profile/minitel-emulator" "$app/Contents/MacOS/"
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
echo 'run it with: open "target/Minitel Emulator.app"'
