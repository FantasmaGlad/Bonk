#!/usr/bin/env bash
# Usage: boot-qemu.sh <bonk> <catalog image id> <mode> <work dir> <proof> [boot-qemu.py options]
set -euo pipefail

bonk=$1
image=$2
mode=$3
work=$4
proof=$5
shift 5
mkdir -p "$work"
here=$(cd "$(dirname "$0")" && pwd)

# Link and hash come from the signed catalog, as for a user who picks the image in Bonk.
"$bonk" write --simulate "$work/drive.img" --image "$image" --cache-dir "$work/cache" --yes --progress none

loader=${LOADER:-grub}
if [ "$mode" = bios ]; then
  loader=${BIOS_LOADER:-$loader}
fi
python3 "$here/boot-qemu.py" "$work/drive.img" "$mode" "$loader" "$proof" "$work" "$@"
