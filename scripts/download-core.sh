#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/core.env
mkdir -p app/libs
file=$(mktemp)
trap 'rm -f "$file"' EXIT
curl -fsSL --retry 4 -o "$file" "https://github.com/2dust/AndroidLibXrayLite/releases/download/$ANDROID_LIB_VERSION/libv2ray.aar"
echo "$ANDROID_LIB_SHA256  $file" | sha256sum --check
mv "$file" app/libs/libv2ray.aar
