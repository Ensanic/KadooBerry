#!/usr/bin/env bash
# Every package must carry the same version, and a release tag must match it.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' windows/Cargo.toml | head -1)
[ -n "$version" ] || { echo "No version in windows/Cargo.toml" >&2; exit 1; }
status=0
check() {
  if [ "$2" != "$version" ]; then
    echo "$1 has version '$2', but windows/Cargo.toml has '$version'" >&2
    status=1
  fi
}
check windows/Cargo.lock "$(grep -A1 '^name = "kadooberry"' windows/Cargo.lock | sed -n 's/^version = "\(.*\)"/\1/p')"
check windows/tauri.conf.json "$(sed -n 's/^  "version": "\(.*\)",*/\1/p' windows/tauri.conf.json)"
check windows/setup.iss "$(sed -n 's/^AppVersion=\([^[:space:]]*\).*/\1/p' windows/setup.iss)"
check app/build.gradle.kts "$(sed -n 's/^ *versionName = "\(.*\)"/\1/p' app/build.gradle.kts)"
if [[ "${GITHUB_REF:-}" == refs/tags/v* ]]; then
  tag=${GITHUB_REF#refs/tags/v}
  check "Release tag v$tag" "${tag%%-*}"
fi
[ "$status" -ne 0 ] || echo "Version $version"
exit "$status"
