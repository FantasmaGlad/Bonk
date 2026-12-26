#!/usr/bin/env bash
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
    if [[ "$TARGET" == *-musl ]]; then options+=(--also musl "$zig/lib/libc/musl/COPYRIGHT"); fi
    ;;
esac
if [ "$TOOL" = build-std ]; then options+=(--library "$(rustc -vV | sed -n 's/^host: //p')"); fi
"$python" "$here/notices.py" bonk "$output" "${options[@]}" "$@"
