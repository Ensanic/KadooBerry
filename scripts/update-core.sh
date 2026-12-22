#!/usr/bin/env bash
# Move the bundled Xray core to the latest stable release, as part of preparing an app release.
# With --check, only report whether scripts/core.env is current.
#
# Android gets its core through AndroidLibXrayLite, so this picks the newest build of that
# library made from the very same Xray commit. Without one, nothing changes.
# To stay on an older core, for example after a failed compatibility test, add a line
# HOLD=reason to scripts/core.env. Remove it to move on again.
set -euo pipefail
cd "$(dirname "$0")/.."
pins=scripts/core.env

api() {
  local auth=()
  [ -z "${GH_TOKEN:-}" ] || auth=(-H "Authorization: Bearer $GH_TOKEN")
  curl -fsSL --retry 3 ${auth[@]+"${auth[@]}"} "https://api.github.com/repos/$1"
}
digest() { # release JSON on stdin, asset name
  jq -er --arg name "$1" '.assets[] | select(.name == $name) | .digest // "" | ltrimstr("sha256:")
    | select(test("^[0-9a-f]{64}$"))'
}

if grep -q '^HOLD=' "$pins"; then
  echo "The core is held back: $(grep '^HOLD=' "$pins" | cut -d= -f2-)"
  exit 0
fi

xray=$(api XTLS/Xray-core/releases/latest)
version=$(jq -er .tag_name <<<"$xray")
commit=$(api "XTLS/Xray-core/commits/$version" | jq -er .sha)
windows=$(digest Xray-windows-64.zip <<<"$xray")
linux=$(digest Xray-linux-64.zip <<<"$xray")

library=
while read -r tag; do
  # go.mod names a commit by its first 12 characters.
  if curl -fsSL --retry 3 "https://raw.githubusercontent.com/2dust/AndroidLibXrayLite/$tag/go.mod" |
      grep -q "xtls/xray-core .*${commit:0:12}"; then
    library=$tag
    break
  fi
done < <(api '2dust/AndroidLibXrayLite/releases?per_page=15' | jq -r '.[] | select(.draft or .prerelease | not) | .tag_name')
if [ -z "$library" ]; then
  echo "No Android library is built from Xray $version yet, so the core stays as it is."
  exit 0
fi
aar=$(api "2dust/AndroidLibXrayLite/releases/tags/$library" | digest libv2ray.aar)

next=$(mktemp)
trap 'rm -f "$next"' EXIT
grep '^#' "$pins" >"$next"
cat >>"$next" <<EOF
XRAY_VERSION=$version
XRAY_COMMIT=$commit
XRAY_WINDOWS_SHA256=$windows
XRAY_LINUX_SHA256=$linux
ANDROID_LIB_VERSION=$library
ANDROID_LIB_SHA256=$aar
EOF
if cmp -s "$next" "$pins"; then
  echo "The core is current: Xray $version, Android library $library."
elif [ "${1:-}" = --check ]; then
  diff "$pins" "$next" || true
  exit 1
else
  cat "$next" >"$pins"
  echo "Moved to Xray $version, Android library $library. The app's tests check it on every platform."
fi
