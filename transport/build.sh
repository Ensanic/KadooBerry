#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
export GOTOOLCHAIN=auto
compile() {
  go build -mod=mod -trimpath -tags with_quic -ldflags="-s -w" "$@" .
}
case "$1" in
  android)
    toolchain="${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME}/toolchains/llvm/prebuilt/linux-x86_64/bin"
    for entry in arm64-v8a:arm64:aarch64-linux-android armeabi-v7a:arm:armv7a-linux-androideabi x86_64:amd64:x86_64-linux-android; do
      IFS=: read -r abi arch target <<< "$entry"
      dir="../app/build/generated/transport/$abi"
      mkdir -p "$dir"
      export GOOS=android GOARCH="$arch" CGO_ENABLED=1 CC="$toolchain/${target}26-clang"
      compile -buildmode=pie -o "$dir/libkbtransport.so"
    done ;;
  linux) CGO_ENABLED=0 compile -o ../build/xray-linux/kb-transport ;;
  macos)
    for arch in amd64 arm64; do
      GOARCH=$arch CGO_ENABLED=0 compile -o "../build/transport-$arch"
    done
    lipo -create ../build/transport-{amd64,arm64} -output "$2/kb-transport"
    codesign --force --sign - "$2/kb-transport" ;;
  *) exit 2 ;;
esac
