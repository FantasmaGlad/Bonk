#!/usr/bin/env bash
# Usage: demarrage-vault.sh <bonk> <catalog image id> <work dir> <proof> [demarrage-qemu.py options]
# MODE: uefi (default) or bios. FAMILLES: vault families file, for a family the catalog does not serve yet.
set -euo pipefail

bonk=$1
image=$2
travail=$3
preuve=$4
shift 4
mkdir -p "$travail"
ici=$(cd "$(dirname "$0")" && pwd)
cle="$travail/cle.img"
familles=()
if [ -n "${FAMILLES:-}" ]; then familles=(--families "$FAMILLES"); fi

"$bonk" vault init --simulate "$cle" --size "${VAULT_SIZE:-$((3 << 30))}" --yes --progress none --cache-dir "$travail/cache" "${familles[@]}"

# Link and hash come from the signed catalog; Bonk checks the hash of what it downloads.
iso=$("$bonk" catalog download "$image" --cache-dir "$travail/cache" --quiet --json |
  python3 -c 'import json, sys; print(json.load(sys.stdin)["download"]["path"])')
nom=${iso##*/}
mv "$iso" "$travail/$nom"

# COPIE=bonk: added by `bonk vault add`; otherwise as a user would put it there, by the system's exFAT driver.
if [ "${COPIE:-}" = bonk ]; then
  "$bonk" vault add --simulate "$cle" "$travail/$nom" --yes --progress none "${familles[@]}"
elif sudo -n true 2> /dev/null; then
  boucle=$(sudo losetup --find --partscan --show "$cle")
  point=$(mktemp -d)
  sudo mount -t exfat "${boucle}p1" "$point"
  sudo cp "$travail/$nom" "$point/"
  sudo umount "$point"
  sudo losetup --detach "$boucle"
else
  boucle=$(udisksctl loop-setup --no-user-interaction --file "$cle" | grep -o '/dev/loop[0-9]*')
  # The desktop may have mounted it already: only a missing mount point is a failure.
  udisksctl mount --no-user-interaction --block-device "${boucle}p1" > /dev/null || true
  point=$(findmnt --noheadings --output TARGET "${boucle}p1") || {
    echo "ERREUR : ${boucle}p1 non monté" >&2
    exit 1
  }
  cp "$travail/$nom" "$point/"
  sync
  udisksctl unmount --no-user-interaction --block-device "${boucle}p1" > /dev/null
fi
"$bonk" vault list --simulate "$cle"

python3 "$ici/demarrage-qemu.py" "$cle" "${MODE:-uefi}" grub "$preuve" "$travail" "$@"
