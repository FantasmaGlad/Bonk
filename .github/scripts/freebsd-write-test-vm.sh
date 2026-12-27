#!/bin/sh
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
bonk=/bonk-write/bonk
image=/bonk-write/boot.img
failed=0

passes() {
  name=$1
  shift
  if "$@"; then echo "PASS $name"; else echo "FAIL $name"; failed=1; fi
}

refused() {
  name=$1
  shift
  if "$@"; then echo "FAIL $name"; failed=1; else echo "PASS $name"; fi
}

disk_id() {
  "$bonk" list --all 2>/dev/null | awk -v path="/dev/$1" '$2 == path { print $1 }'
}

mounted="mount | grep -q ' on /media/KEYDATA '"

gpart create -s mbr da0 && gpart add -t fat32lba da0 && newfs_msdos -L KEYDATA /dev/da0s1 > /dev/null
mkdir -p /media/KEYDATA && mount -t msdosfs /dev/da0s1 /media/KEYDATA
"$bonk" list --all
key=$(disk_id da0)
system=$(disk_id vtbd0)
passes "key offered" test -n "$key"
passes "listing without privileges" su -m nobody -c "$bonk list --all > /dev/null"
refused "write without privileges" su -m nobody -c "$bonk write $key $image --mode raw --yes --progress none"
passes "key still mounted after the refusal" sh -c "$mounted"
refused "write to the system disk" "$bonk" write "$system" "$image" --mode raw --yes --allow-virtual --progress none
passes "raw write" "$bonk" write "$key" "$image" --mode raw --yes --progress none
refused "key unmounted by the write" sh -c "$mounted"
passes "verify" "$bonk" verify "$key" "$image"
passes "table reread by the system" sh -c 'gpart show da0 | grep -q fat32lba'
passes "capture replayed" sh -c "$bonk diagnose --capture --output /tmp/capture.json > /dev/null && $bonk --fixture /tmp/capture.json list --all"
exit $failed
