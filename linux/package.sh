#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(grep -m1 '^version' windows/Cargo.toml | cut -d'"' -f2)
mkdir -p build/xray-linux build/dist

# 1. Fetch & verify Xray-core Linux x86_64
XRAY_ZIP="build/xray-linux-64.zip"
XRAY_SHA="b651f7e1d9966ee2c1b1ee1bf8b52c72771824d3065dce96bbc8bcc19ed95f82"
if [ ! -f "$XRAY_ZIP" ] || ! echo "$XRAY_SHA  $XRAY_ZIP" | sha256sum --check --status; then
  curl -fsSL --retry 4 -o "$XRAY_ZIP" \
    "https://github.com/XTLS/Xray-core/releases/download/v26.11.9/Xray-linux-64.zip"
  echo "$XRAY_SHA  $XRAY_ZIP" | sha256sum --check
fi
unzip -oq "$XRAY_ZIP" -d build/xray-linux
chmod +x build/xray-linux/xray

# 2. Run Rust tests (with real Xray core) and compile release binary
export KASRANG_TEST_XRAY="$(realpath build/xray-linux/xray)"
cargo test --locked --release --manifest-path windows/Cargo.toml
cargo build --locked --release --manifest-path windows/Cargo.toml

BIN="windows/target/release/kasrang"
XRAY="build/xray-linux/xray"
ICON="windows/icons/icon.png"

DESKTOP_ENTRY="[Desktop Entry]
Type=Application
Name=KasraNG
Comment=Xray-core VPN client
Exec=/usr/lib/kasrang/kasrang %u
Icon=kasrang
Terminal=false
Categories=Network;Utility;
StartupWMClass=kasrang
"

# 3. Package Debian / Ubuntu (.deb)
DEB_ROOT="build/pkg-deb"
rm -rf "$DEB_ROOT"
mkdir -p "$DEB_ROOT/DEBIAN" "$DEB_ROOT/usr/lib/kasrang/licenses" \
  "$DEB_ROOT/usr/bin" "$DEB_ROOT/usr/share/applications" \
  "$DEB_ROOT/usr/share/icons/hicolor/256x256/apps"
install -m755 "$BIN" "$DEB_ROOT/usr/lib/kasrang/kasrang"
install -m755 "$XRAY" "$DEB_ROOT/usr/lib/kasrang/xray"
cp -f build/xray-linux/LICENSE* IP-DATA.md "$DEB_ROOT/usr/lib/kasrang/licenses/" 2>/dev/null || true
ln -sf /usr/lib/kasrang/kasrang "$DEB_ROOT/usr/bin/kasrang"
printf '%s' "$DESKTOP_ENTRY" > "$DEB_ROOT/usr/share/applications/kasrang.desktop"
install -m644 "$ICON" "$DEB_ROOT/usr/share/icons/hicolor/256x256/apps/kasrang.png"
cat > "$DEB_ROOT/DEBIAN/control" <<EOF
Package: kasrang
Version: ${VERSION}
Section: net
Priority: optional
Architecture: amd64
Depends: libwebkit2gtk-4.1-0 | libwebkit2gtk-4.0-37, libgtk-3-0, libayatana-appindicator3-1 | libappindicator3-1
Maintainer: Kasra-Borjloo <kasraborjloo2009@gmail.com>
Description: KasraNG Xray-core VPN client for Linux
 Offline country routing, TUN and LAN proxy sharing, split tunneling, and encrypted portable backups.
EOF
dpkg-deb --build --root-owner-group "$DEB_ROOT" "build/dist/KasraNG-Linux-amd64.deb"

# 4. Package Portable Tarball (Arch / Manjaro / Fedora / openSUSE / any Linux)
TAR_ROOT="build/pkg-tar/KasraNG-${VERSION}-linux-x86_64"
rm -rf "build/pkg-tar"
mkdir -p "$TAR_ROOT/licenses"
install -m755 "$BIN" "$TAR_ROOT/kasrang"
install -m755 "$XRAY" "$TAR_ROOT/xray"
install -m644 "$ICON" "$TAR_ROOT/kasrang.png"
cp -f build/xray-linux/LICENSE* IP-DATA.md "$TAR_ROOT/licenses/" 2>/dev/null || true
cat > "$TAR_ROOT/install.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
DIR="$(cd "$(dirname "$0")" && pwd)"
sudo install -d /opt/kasrang/licenses /usr/local/bin /usr/share/applications /usr/share/icons/hicolor/256x256/apps
sudo install -m755 "$DIR/kasrang" /opt/kasrang/kasrang
sudo install -m755 "$DIR/xray" /opt/kasrang/xray
sudo cp -f "$DIR/licenses/"* /opt/kasrang/licenses/ 2>/dev/null || true
sudo ln -sf /opt/kasrang/kasrang /usr/local/bin/kasrang
sudo install -m644 "$DIR/kasrang.png" /usr/share/icons/hicolor/256x256/apps/kasrang.png
sudo tee /usr/share/applications/kasrang.desktop >/dev/null <<'DESK'
[Desktop Entry]
Type=Application
Name=KasraNG
Comment=Xray-core VPN client
Exec=/opt/kasrang/kasrang %u
Icon=kasrang
Terminal=false
Categories=Network;Utility;
StartupWMClass=kasrang
DESK
echo "Installed KasraNG to /opt/kasrang. Launch from your app menu or run: kasrang"
EOF
chmod +x "$TAR_ROOT/install.sh"
tar -C build/pkg-tar -czf "build/dist/KasraNG-Linux-x86_64.tar.gz" "KasraNG-${VERSION}-linux-x86_64"

# 5. Package Universal AppImage (runs directly on Arch, Ubuntu, Debian, Fedora, openSUSE, etc.)
APPDIR="build/KasraNG.AppDir"
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/icons/hicolor/256x256/apps"
install -m755 "$BIN" "$APPDIR/usr/bin/kasrang"
install -m755 "$XRAY" "$APPDIR/usr/bin/xray"
install -m644 "$ICON" "$APPDIR/kasrang.png"
install -m644 "$ICON" "$APPDIR/usr/share/icons/hicolor/256x256/apps/kasrang.png"
cat > "$APPDIR/kasrang.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=KasraNG
Exec=kasrang
Icon=kasrang
Categories=Network;
EOF
cat > "$APPDIR/AppRun" <<'EOF'
#!/usr/bin/env bash
HERE="$(dirname "$(readlink -f "${0}")")"
exec "$HERE/usr/bin/kasrang" "$@"
EOF
chmod +x "$APPDIR/AppRun"

APPIMAGETOOL="build/appimagetool-x86_64.AppImage"
if [ ! -f "$APPIMAGETOOL" ]; then
  curl -fsSL --retry 4 -o "$APPIMAGETOOL" \
    "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage"
  chmod +x "$APPIMAGETOOL"
fi
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGETOOL" --no-appstream "$APPDIR" "build/dist/KasraNG-Linux-x86_64.AppImage"
chmod +x "build/dist/KasraNG-Linux-x86_64.AppImage"

# 6. Package RPM (Fedora / RHEL / openSUSE) if rpmbuild is available
if command -v rpmbuild >/dev/null 2>&1; then
  RPM_TOP="$(realpath build/rpmbuild)"
  rm -rf "$RPM_TOP"
  mkdir -p "$RPM_TOP"/{BUILD,RPMS,SOURCES,SPECS,SRPMS}
  cat > "$RPM_TOP/SPECS/kasrang.spec" <<EOF
Name: kasrang
Version: ${VERSION}
Release: 1
Summary: KasraNG Xray-core VPN client
License: GPL-3.0-or-later
Requires: webkit2gtk4.1, gtk3
%define _build_id_links none

%description
KasraNG Xray-core VPN client for Linux.

%install
mkdir -p %{buildroot}/usr/lib/kasrang/licenses %{buildroot}/usr/bin %{buildroot}/usr/share/applications %{buildroot}/usr/share/icons/hicolor/256x256/apps
install -m755 $(realpath "$BIN") %{buildroot}/usr/lib/kasrang/kasrang
install -m755 $(realpath "$XRAY") %{buildroot}/usr/lib/kasrang/xray
ln -sf /usr/lib/kasrang/kasrang %{buildroot}/usr/bin/kasrang
install -m644 $(realpath "$ICON") %{buildroot}/usr/share/icons/hicolor/256x256/apps/kasrang.png
cat > %{buildroot}/usr/share/applications/kasrang.desktop <<'DESK'
[Desktop Entry]
Type=Application
Name=KasraNG
Comment=Xray-core VPN client
Exec=/usr/lib/kasrang/kasrang %u
Icon=kasrang
Terminal=false
Categories=Network;Utility;
StartupWMClass=kasrang
DESK

%files
/usr/lib/kasrang
/usr/bin/kasrang
/usr/share/applications/kasrang.desktop
/usr/share/icons/hicolor/256x256/apps/kasrang.png
EOF
  rpmbuild --define "_topdir $RPM_TOP" -bb "$RPM_TOP/SPECS/kasrang.spec"
  cp "$RPM_TOP"/RPMS/x86_64/kasrang-*.rpm "build/dist/KasraNG-Linux-x86_64.rpm"
fi

ls -lh build/dist/
