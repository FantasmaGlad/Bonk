#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
set -euo pipefail

if [ $# -eq 0 ]; then
  echo "usage: TARGET=<triple> TOOL=<zigbuild|build|ndk|build-std> target-notices.sh <output> [--no-default-features]" >&2
  exit 2
fi
here=$(cd "$(dirname "$0")" && pwd)
output=$1
shift
python=python3
if [ "${RUNNER_OS:-}" = Windows ]; then python=python; fi
options=(--target "${TARGET:?}")
case "${TOOL:?}" in
  zigbuild | build-std)
    zig=$("$python" -c 'import pathlib, ziglang; print(pathlib.Path(ziglang.__file__).parent)')
    options+=(--also "Zig runtime" "$zig/LICENSE")
    case "$TARGET" in
      *-musl) options+=(--also musl "$zig/lib/libc/musl/COPYRIGHT") ;;
      *-freebsd) options+=(--also "FreeBSD startup files" "$zig/lib/libc/freebsd/COPYRIGHT") ;;
    esac
    ;;
  ndk) options+=(--also "Android NDK" "$("$here/../../android/ndk-bin.sh")/../sysroot/NOTICE") ;;
esac
if [ "$TOOL" = build-std ]; then options+=(--library "$(rustc -vV | sed -n 's/^host: //p')"); fi
"$python" "$here/notices.py" bonk "$output" "${options[@]}" "$@"
