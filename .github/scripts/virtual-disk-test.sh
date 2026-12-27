#!/bin/sh
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
# sudo: macOS only gives raw access to root, and authopen would ask for a password on screen.
set -eu
cargo build -p bonk --locked
bonk="$PWD/target/debug/bonk"
image="${RUNNER_TEMP:-/tmp}/test.img"
disk=$(hdiutil attach -nomount ram://131072 | awk '{print $1}')
trap 'hdiutil detach "$disk" >/dev/null 2>&1 || true' EXIT
dd if=/dev/urandom of="$image" bs=1048576 count=4 2>/dev/null
printf '\125\252' | dd of="$image" bs=1 seek=510 conv=notrunc 2>/dev/null

read_disks() {
  "$bonk" list --all --allow-virtual --json | python3 -c "
import json,sys
disks=json.load(sys.stdin)['disks']
$1"
}
id=$(read_disks "print(next(d['id'] for d in disks if d['path']=='$disk' and d['eligibility']['verdict']=='offered'))")
system=$(read_disks "s=[d for d in disks if any(p['is_system_volume'] for p in d['partitions'])]
assert len(s)==1 and s[0]['eligibility']['verdict']=='excluded', s
print(s[0]['id'])")

sudo "$bonk" write "$id" "$image" --allow-virtual --mode raw --yes
sudo "$bonk" verify "$id" "$image" --allow-virtual

sudo "$bonk" format "$id" --fs fat32 --label TEST --allow-virtual --yes
sudo "$bonk" format "$id" --fs exfat --label TEST --allow-virtual --yes

code=0
sudo "$bonk" write "$system" "$image" --allow-virtual --mode raw --yes || code=$?
test "$code" -eq 3
