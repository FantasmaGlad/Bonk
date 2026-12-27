#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
set -euo pipefail
sdk=${ANDROID_HOME:-$HOME/Android/Sdk}
version=$(cat "$(dirname "$0")/ndk-version")
bin=$sdk/ndk/$version/toolchains/llvm/prebuilt/linux-x86_64/bin
if [ ! -d "$bin" ]; then
  echo "ERROR: NDK $version of android/ndk-version is not in $sdk/ndk; install it with: sdkmanager \"ndk;$version\"" >&2
  exit 1
fi
echo "$bin"
