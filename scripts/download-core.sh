#!/usr/bin/env bash
# Downloads the Xray core AAR (AndroidLibXrayLite) into app/libs/.
# The AAR (~62 MB) is not committed to git.
set -euo pipefail
VERSION="${1:-v26.12.11}"
cd "$(dirname "$0")/.."
mkdir -p app/libs
curl -L -o app/libs/libv2ray.aar \
  "https://github.com/2dust/AndroidLibXrayLite/releases/download/${VERSION}/libv2ray.aar"
echo "Downloaded libv2ray.aar (${VERSION})"
