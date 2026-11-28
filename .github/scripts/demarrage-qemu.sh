#!/usr/bin/env bash
# Usage: demarrage-qemu.sh <bonk> <catalog image id> <mode> <work dir> <proof> [demarrage-qemu.py options]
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
"$bonk" write --simulate "$work/cle.img" --image "$image" --cache-dir "$work/cache" --yes --progress none

loader=${CHARGEUR:-grub}
if [ "$mode" = bios ]; then
  loader=${CHARGEUR_BIOS:-$loader}
fi
python3 "$here/demarrage-qemu.py" "$work/cle.img" "$mode" "$loader" "$proof" "$work" "$@"
