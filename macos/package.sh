#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/core.env
version=$(grep -m1 '^version' windows/Cargo.toml | cut -d'"' -f2)
app=build/macos/KadooBerry.app
bin="$app/Contents/MacOS"
resources="$app/Contents/Resources"
mkdir -p "$bin" "$resources/licenses" build/dist
fetch() {
  local name="$1" digest="$2" dir="build/mac-$1"
  mkdir -p "$dir"
  curl -fLSs --retry 4 -o "$dir/core.zip" "https://github.com/XTLS/Xray-core/releases/download/$XRAY_VERSION/Xray-macos-$name.zip"
  echo "$digest  $dir/core.zip" | shasum -a 256 -c -
  unzip -qo "$dir/core.zip" -d "$dir"
  chmod +x "$dir/xray"
}
fetch arm64-v8a 233f0c66681cd0726f81a6b2b6ed6a5710869e312047b522e46ed53035bebd26
fetch 64 488963e676e06f5e48547f9dd38116aaca8de4234959b4272ae8f284e658dfd0
lipo -create build/mac-{arm64-v8a,64}/xray -output "$bin/xray"
codesign --force --sign - "$bin/xray"
"$bin/xray" version
rustup target add aarch64-apple-darwin x86_64-apple-darwin
export MACOSX_DEPLOYMENT_TARGET=11.0
for cpu in aarch64 x86_64; do
  cargo build --locked --release --manifest-path windows/Cargo.toml --target "$cpu-apple-darwin"
done
lipo -create windows/target/{aarch64,x86_64}-apple-darwin/release/kadooberry -output "$bin/kadooberry"
for exe in "$bin/kadooberry" "$bin/xray"; do
  lipo "$exe" -verify_arch x86_64 arm64
done
mkdir -p build/icon.iconset
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" windows/icons/icon.png --out "build/icon.iconset/icon_${size}x${size}.png" >/dev/null
  sips -z "$((size*2))" "$((size*2))" windows/icons/icon.png --out "build/icon.iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns build/icon.iconset -o "$resources/icon.icns"
cp IP-DATA.md licenses/FONT-LICENSE-*.txt build/mac-64/LICENSE* "$resources/licenses"
cp LICENSE "$resources/licenses/KadooBerry-GPL.txt"
cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>kadooberry</string>
<key>CFBundleIdentifier</key><string>com.kadooberry.desktop</string>
<key>CFBundleName</key><string>KadooBerry</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleIconFile</key><string>icon.icns</string>
<key>CFBundleShortVersionString</key><string>${version%%-*}</string>
<key>CFBundleVersion</key><string>$(sed -n 's/^ *versionCode = //p' app/build.gradle.kts)</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
EOF
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
ln -s /Applications build/macos/Applications
# Account for the logical size of cloned and compressed files, HFS+ metadata
# and the temporary volume's free space before compressing the final image.
payload=$(find build/macos -type f -exec stat -f %z {} + | awk '{sum += $1} END {print int(sum/1048576)+1}')
hdiutil create -volname KadooBerry -fs HFS+ -size "$((payload + 128))m" -srcfolder build/macos -format UDZO -ov build/dist/KadooBerry-macOS-Universal.dmg
hdiutil verify build/dist/KadooBerry-macOS-Universal.dmg
