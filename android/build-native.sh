#!/usr/bin/env bash
set -euo pipefail
SDK=${ANDROID_HOME:-$HOME/Android/Sdk}
NDK=${ANDROID_NDK_HOME:-$(find "$SDK/ndk" -mindepth 1 -maxdepth 1 | sort -V | tail -1)}
BIN=$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin
export PATH="$BIN:$PATH"
root=$(cd "$(dirname "$0")/.." && pwd)
options=()
# The write test only exists in a build made for the test key.
if [ -n "${BONK_BENCH_SERIAL:-}" ]; then
  options=(--features bench)
fi
# Rust target, Android ABI directory, NDK compiler prefix (API level 26, the minSdk).
for entry in "aarch64-linux-android arm64-v8a aarch64-linux-android26" "x86_64-linux-android x86_64 x86_64-linux-android26"; do
  read -r target abi compiler <<< "$entry"
  variable=$(echo "$target" | tr '[:lower:]-' '[:upper:]_')
  export "CARGO_TARGET_${variable}_LINKER=$compiler-clang"
  export "CC_${target//-/_}=$compiler-clang"
  export "AR_${target//-/_}=llvm-ar"
  cargo build --manifest-path "$root/Cargo.toml" -p bonk-android --release --target "$target" "${options[@]}"
  mkdir -p "$1/$abi"
  cp "$root/target/$target/release/libbonk_android.so" "$1/$abi/"
done
