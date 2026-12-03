#!/usr/bin/env bash
# Usage: boot-vault.sh <bonk> <catalog image id> <work dir> <proof> [boot-qemu.py options]
# MODE: uefi (default) or bios. FAMILIES: vault families file, for a family the catalog does not serve yet.
set -euo pipefail

bonk=$1
image=$2
work=$3
proof=$4
shift 4
mkdir -p "$work"
here=$(cd "$(dirname "$0")" && pwd)
drive="$work/drive.img"
families=()
if [ -n "${FAMILIES:-}" ]; then families=(--families "$FAMILIES"); fi

"$bonk" vault init --simulate "$drive" --size "${VAULT_SIZE:-$((3 << 30))}" --yes --progress none --cache-dir "$work/cache" "${families[@]}"

# Link and hash come from the signed catalog; Bonk checks the hash of what it downloads.
iso=$("$bonk" catalog download "$image" --cache-dir "$work/cache" --quiet --json |
  python3 -c 'import json, sys; print(json.load(sys.stdin)["download"]["path"])')
name=${iso##*/}
mv "$iso" "$work/$name"

# COPY=bonk: added by `bonk vault add`; otherwise as a user would put it there, by the system's exFAT driver.
if [ "${COPY:-}" = bonk ]; then
  "$bonk" vault add --simulate "$drive" "$work/$name" --yes --progress none "${families[@]}"
elif sudo -n true 2> /dev/null; then
  loop=$(sudo losetup --find --partscan --show "$drive")
  mnt=$(mktemp -d)
  sudo mount -t exfat "${loop}p1" "$mnt"
  sudo cp "$work/$name" "$mnt/"
  sudo umount "$mnt"
  sudo losetup --detach "$loop"
else
  loop=$(udisksctl loop-setup --no-user-interaction --file "$drive" | grep -o '/dev/loop[0-9]*')
  # The desktop may have mounted it already: only a missing mount point is a failure.
  udisksctl mount --no-user-interaction --block-device "${loop}p1" > /dev/null || true
  mnt=$(findmnt --noheadings --output TARGET "${loop}p1") || {
    echo "error: ${loop}p1 is not mounted" >&2
    exit 1
  }
  cp "$work/$name" "$mnt/"
  sync
  udisksctl unmount --no-user-interaction --block-device "${loop}p1" > /dev/null
fi
"$bonk" vault list --simulate "$drive"

python3 "$here/boot-qemu.py" "$drive" "${MODE:-uefi}" grub "$proof" "$work" "$@"
