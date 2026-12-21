#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p app/libs
file=$(mktemp)
trap 'rm -f "$file"' EXIT
curl -fsSL --retry 4 -o "$file" https://github.com/2dust/AndroidLibXrayLite/releases/download/v26.12.11/libv2ray.aar
echo "228e169a49c44a7f49474c8eff900201c035f2e1abe16088dfeeaee491544d20  $file" | sha256sum --check
mv "$file" app/libs/libv2ray.aar
