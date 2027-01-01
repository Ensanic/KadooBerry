#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(grep -m1 '^version' windows/Cargo.toml | cut -d'"' -f2)
source scripts/core.env
mkdir -p build/xray-linux build/dist

# 1. Fetch & verify Xray-core Linux x86_64
XRAY_ZIP="build/xray-linux-64.zip"
XRAY_SHA="$XRAY_LINUX_SHA256"
if [ ! -f "$XRAY_ZIP" ] || ! echo "$XRAY_SHA  $XRAY_ZIP" | sha256sum --check --status; then
  curl -fsSL --retry 4 -o "$XRAY_ZIP" \
    "https://github.com/XTLS/Xray-core/releases/download/$XRAY_VERSION/Xray-linux-64.zip"
  echo "$XRAY_SHA  $XRAY_ZIP" | sha256sum --check
fi
unzip -oq "$XRAY_ZIP" -d build/xray-linux
chmod +x build/xray-linux/xray
bash transport/build.sh linux

# 2. Run Rust tests (with real Xray core) and compile release binary
export KASRANG_TEST_XRAY="$(realpath build/xray-linux/xray)"
cargo test --locked --release --manifest-path windows/Cargo.toml
cargo build --locked --release --manifest-path windows/Cargo.toml

BIN="windows/target/release/kadooberry"
XRAY="build/xray-linux/xray"
ICON="windows/icons/icon.png"

DESKTOP_ENTRY="[Desktop Entry]
Type=Application
Name=KadooBerry
Name[fa]=کدوبری
Comment=Xray-core VPN client
Exec=/usr/lib/kadooberry/kadooberry %u
Icon=kadooberry
Terminal=false
Categories=Network;Utility;
StartupWMClass=kadooberry
MimeType=x-scheme-handler/kadooberry;
"

# 3. Package Debian / Ubuntu (.deb)
DEB_ROOT="build/pkg-deb"
rm -rf "$DEB_ROOT"
mkdir -p "$DEB_ROOT/DEBIAN" "$DEB_ROOT/usr/lib/kadooberry/licenses" \
  "$DEB_ROOT/usr/bin" "$DEB_ROOT/usr/share/applications" \
  "$DEB_ROOT/usr/share/icons/hicolor/256x256/apps"
install -m755 "$BIN" "$DEB_ROOT/usr/lib/kadooberry/kadooberry"
install -m755 "$XRAY" "$DEB_ROOT/usr/lib/kadooberry/xray"
install -m755 build/xray-linux/kb-transport "$DEB_ROOT/usr/lib/kadooberry/kb-transport"
cp -f build/xray-linux/LICENSE* IP-DATA.md "$DEB_ROOT/usr/lib/kadooberry/licenses/" 2>/dev/null || true
install -m644 LICENSE "$DEB_ROOT/usr/lib/kadooberry/licenses/KadooBerry-GPL.txt"
install -m644 licenses/SING-BOX.txt licenses/FONT-LICENSE-*.txt "$DEB_ROOT/usr/lib/kadooberry/licenses/"
ln -sf /usr/lib/kadooberry/kadooberry "$DEB_ROOT/usr/bin/kadooberry"
printf '%s' "$DESKTOP_ENTRY" > "$DEB_ROOT/usr/share/applications/kadooberry.desktop"
install -m644 "$ICON" "$DEB_ROOT/usr/share/icons/hicolor/256x256/apps/kadooberry.png"
cat > "$DEB_ROOT/DEBIAN/control" <<EOF
Package: kadooberry
Replaces: kasrang
Conflicts: kasrang
Version: ${VERSION/-/\~}
Section: net
Priority: optional
Architecture: amd64
Depends: libwebkit2gtk-4.1-0 | libwebkit2gtk-4.0-37, libgtk-3-0, libayatana-appindicator3-1 | libappindicator3-1
Recommends: nftables
Maintainer: ENSANIC
Description: KadooBerry Xray-core VPN client for Linux
 Offline country routing, TUN and LAN proxy sharing, split tunneling, and encrypted portable backups.
EOF
dpkg-deb -Zxz -z9 -Sextreme --build --root-owner-group "$DEB_ROOT" "build/dist/KadooBerry-Linux-amd64.deb"

# 4. Package Portable Tarball (Arch / Manjaro / Fedora / openSUSE / any Linux)
TAR_ROOT="build/pkg-tar/KadooBerry-${VERSION}-linux-x86_64"
rm -rf "build/pkg-tar"
mkdir -p "$TAR_ROOT/licenses"
install -m755 "$BIN" "$TAR_ROOT/kadooberry"
install -m755 "$XRAY" "$TAR_ROOT/xray"
install -m755 build/xray-linux/kb-transport "$TAR_ROOT/kb-transport"
install -m644 "$ICON" "$TAR_ROOT/kadooberry.png"
cp -f build/xray-linux/LICENSE* IP-DATA.md "$TAR_ROOT/licenses/" 2>/dev/null || true
install -m644 LICENSE "$TAR_ROOT/licenses/KadooBerry-GPL.txt"
install -m644 licenses/SING-BOX.txt licenses/FONT-LICENSE-*.txt "$TAR_ROOT/licenses/"
cat > "$TAR_ROOT/install.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
DIR="$(cd "$(dirname "$0")" && pwd)"
sudo install -d /opt/kadooberry/licenses /usr/local/bin /usr/share/applications /usr/share/icons/hicolor/256x256/apps
sudo install -m755 "$DIR/kadooberry" /opt/kadooberry/kadooberry
sudo install -m755 "$DIR/xray" /opt/kadooberry/xray
sudo install -m755 "$DIR/kb-transport" /opt/kadooberry/kb-transport
sudo cp -f "$DIR/licenses/"* /opt/kadooberry/licenses/ 2>/dev/null || true
sudo ln -sf /opt/kadooberry/kadooberry /usr/local/bin/kadooberry
sudo install -m644 "$DIR/kadooberry.png" /usr/share/icons/hicolor/256x256/apps/kadooberry.png
sudo tee /usr/share/applications/kadooberry.desktop >/dev/null <<'DESK'
[Desktop Entry]
Type=Application
Name=KadooBerry
Name[fa]=کدوبری
Comment=Xray-core VPN client
Exec=/opt/kadooberry/kadooberry %u
Icon=kadooberry
Terminal=false
Categories=Network;Utility;
StartupWMClass=kadooberry
MimeType=x-scheme-handler/kadooberry;
DESK
echo "Installed KadooBerry to /opt/kadooberry. Launch from your app menu or run: kadooberry"
EOF
chmod +x "$TAR_ROOT/install.sh"
tar -C build/pkg-tar -I "gzip -9" -cf "build/dist/KadooBerry-Linux-x86_64.tar.gz" "KadooBerry-${VERSION}-linux-x86_64"

# 5. Package Universal AppImage (runs directly on Arch, Ubuntu, Debian, Fedora, openSUSE, etc.)
APPDIR="build/KadooBerry.AppDir"
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/icons/hicolor/256x256/apps"
install -Dm644 LICENSE "$APPDIR/usr/share/licenses/kadooberry/LICENSE"
install -m644 licenses/SING-BOX.txt licenses/FONT-LICENSE-*.txt "$APPDIR/usr/share/licenses/kadooberry/"
install -m755 "$BIN" "$APPDIR/usr/bin/kadooberry"
install -m755 "$XRAY" "$APPDIR/usr/bin/xray"
install -m755 build/xray-linux/kb-transport "$APPDIR/usr/bin/kb-transport"
install -m644 "$ICON" "$APPDIR/kadooberry.png"
install -m644 "$ICON" "$APPDIR/usr/share/icons/hicolor/256x256/apps/kadooberry.png"
cat > "$APPDIR/kadooberry.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=KadooBerry
Exec=kadooberry %u
Icon=kadooberry
Categories=Network;
MimeType=x-scheme-handler/kadooberry;
EOF
cat > "$APPDIR/AppRun" <<'EOF'
#!/usr/bin/env bash
HERE="$(dirname "$(readlink -f "${0}")")"
exec "$HERE/usr/bin/kadooberry" "$@"
EOF
chmod +x "$APPDIR/AppRun"

APPIMAGETOOL="build/appimagetool-x86_64.AppImage"
if [ ! -f "$APPIMAGETOOL" ]; then
  curl -fsSL --retry 4 -o "$APPIMAGETOOL" \
    "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage"
  chmod +x "$APPIMAGETOOL"
fi
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGETOOL" --no-appstream \
  --comp zstd --mksquashfs-opt -b --mksquashfs-opt 1M \
  --mksquashfs-opt -Xcompression-level --mksquashfs-opt 22 "$APPDIR" "build/dist/KadooBerry-Linux-x86_64.AppImage"
chmod +x "build/dist/KadooBerry-Linux-x86_64.AppImage"

# 6. Package RPM (Fedora / RHEL / openSUSE) if rpmbuild is available
if command -v rpmbuild >/dev/null 2>&1; then
  RPM_TOP="$(realpath build/rpmbuild)"
  rm -rf "$RPM_TOP"
  mkdir -p "$RPM_TOP"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}
  cat > "$RPM_TOP/SPECS/kadooberry.spec" <<EOF
Name: kadooberry
Obsoletes: kasrang < ${VERSION/-/\~}-1
Version: ${VERSION/-/\~}
Release: 1
Summary: KadooBerry Xray-core VPN client
License: GPL-3.0-or-later
Requires: webkit2gtk4.1, gtk3
Recommends: nftables, libayatana-appindicator-gtk3
%define _build_id_links none
%define _binary_payload w9.xzdio

%description
KadooBerry Xray-core VPN client for Linux.

%install
mkdir -p %{buildroot}/usr/lib/kadooberry/licenses %{buildroot}/usr/bin %{buildroot}/usr/share/applications %{buildroot}/usr/share/icons/hicolor/256x256/apps
install -m644 $(realpath LICENSE) %{buildroot}/usr/lib/kadooberry/licenses/KadooBerry-GPL.txt
install -m644 $(realpath licenses/SING-BOX.txt licenses/FONT-LICENSE-*.txt | tr '\n' ' ') %{buildroot}/usr/lib/kadooberry/licenses/
install -m755 $(realpath "$BIN") %{buildroot}/usr/lib/kadooberry/kadooberry
install -m755 $(realpath "$XRAY") %{buildroot}/usr/lib/kadooberry/xray
install -m755 $(realpath build/xray-linux/kb-transport) %{buildroot}/usr/lib/kadooberry/kb-transport
ln -sf /usr/lib/kadooberry/kadooberry %{buildroot}/usr/bin/kadooberry
install -m644 $(realpath "$ICON") %{buildroot}/usr/share/icons/hicolor/256x256/apps/kadooberry.png
cat > %{buildroot}/usr/share/applications/kadooberry.desktop <<'DESK'
[Desktop Entry]
Type=Application
Name=KadooBerry
Name[fa]=کدوبری
Comment=Xray-core VPN client
Exec=/usr/lib/kadooberry/kadooberry %u
Icon=kadooberry
Terminal=false
Categories=Network;Utility;
StartupWMClass=kadooberry
MimeType=x-scheme-handler/kadooberry;
DESK

%files
/usr/lib/kadooberry
/usr/bin/kadooberry
/usr/share/applications/kadooberry.desktop
/usr/share/icons/hicolor/256x256/apps/kadooberry.png
EOF
  rpmbuild --define "_topdir $RPM_TOP" -bb "$RPM_TOP/SPECS/kadooberry.spec"
  cp "$RPM_TOP"/RPMS/x86_64/kadooberry-*.rpm "build/dist/KadooBerry-Linux-x86_64.rpm"
fi

ls -lh build/dist/
