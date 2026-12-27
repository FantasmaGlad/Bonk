#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
BIN=$("$root/android/ndk-bin.sh")
export PATH="$BIN:$PATH"
registry=${CARGO_HOME:-$HOME/.cargo}
library=$(rustc --print sysroot)/lib/rustlib/src/rust
commit=$(rustc -vV | sed -n 's/^commit-hash: //p')
RUSTFLAGS="--remap-path-prefix=$registry=/cargo --remap-path-prefix=$root=/bonk --remap-path-prefix=$library=/rustc/$commit"
export RUSTFLAGS
export CFLAGS="-ffile-prefix-map=$registry=/cargo -ffile-prefix-map=$root=/bonk"
options=()
if [ -n "${BONK_BENCH_SERIAL:-}" ]; then
  options=(--features bench)
fi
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
