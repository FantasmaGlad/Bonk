#!/usr/bin/env bash
set -euo pipefail

if [ $# -eq 0 ]; then
  echo "usage: TARGET=<triple> TOOL=<zigbuild|build|ndk|build-std> cargo-target.sh <cargo build arguments>" >&2
  exit 2
fi
here=$(cd "$(dirname "$0")" && pwd)
tool=${TOOL:?}
target=${TARGET:?}
if [ -n "${DEPLOYMENT:-}" ]; then export MACOSX_DEPLOYMENT_TARGET="$DEPLOYMENT"; fi
if [ -n "${TARGET_RUSTFLAGS:-}" ]; then export RUSTFLAGS="$TARGET_RUSTFLAGS"; fi
variable=$(echo "$target" | tr '[:lower:]-' '[:upper:]_')
extra=()
case "$tool" in
  ndk)
    ndk=$(find "$ANDROID_HOME/ndk" -mindepth 1 -maxdepth 1 | sort -V | tail -1)
    bin="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin"
    export "CARGO_TARGET_${variable}_LINKER=$bin/${target}26-clang"
    export "CC_${target//-/_}=$bin/${target}26-clang"
    export "AR_${target//-/_}=$bin/llvm-ar"
    tool=build
    ;;
  build-std)
    wrapper="$here/zig-$target.sh"
    export "CARGO_TARGET_${variable}_LINKER=$wrapper"
    export "CC_${target//-/_}=$wrapper"
    export "AR_${target//-/_}=$wrapper ar"
    export RUSTC_BOOTSTRAP=1
    extra=("-Zbuild-std=std,panic_abort")
    tool=build
    ;;
esac
cargo "$tool" "$@" ${extra[@]+"${extra[@]}"} --target "$target${GLIBC:+.$GLIBC}"
