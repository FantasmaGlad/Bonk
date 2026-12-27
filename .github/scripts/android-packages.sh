#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
set -euo pipefail

if [ $# -lt 1 ]; then
  echo "usage: android-packages.sh <output directory> [suffix of the version]" >&2
  exit 2
fi
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
mkdir -p "$1"
folder=$(cd "$1" && pwd)
suffix=${2:-}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1)

build() {
  (cd "$root/android" && ./gradlew --no-daemon "$@")
}

keep() {
  local file="$folder/bonk-$version$suffix-android-$1"
  cp "$root/android/app/build/outputs/$2" "$file"
  "$here/android_package.py" "$file" "${@:3}"
}

build :app:assembleRelease
keep arm64.apk apk/release/app-arm64-v8a-release.apk arm64-v8a
keep x86_64.apk apk/release/app-x86_64-release.apk x86_64
build -PsinglePackage :app:bundleRelease :app:assembleRelease
keep universal.apk apk/release/app-release.apk arm64-v8a x86_64
keep universal.aab bundle/release/app-release.aab arm64-v8a x86_64
