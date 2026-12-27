#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
set -euo pipefail

if [ $# -lt 3 ] || [ $# -gt 4 ]; then
  echo "usage: freebsd-write-test.sh <FreeBSD bonk executable> <FreeBSD VM image> <work dir> [x86_64|i386]" >&2
  exit 2
fi
bonk=$1
image=$2
work=$3
arch=${4:-x86_64}
here=$(cd "$(dirname "$0")" && pwd)

payload="$work/payload/bonk-write"
mkdir -p "$payload"
cp "$bonk" "$payload/bonk"
cp "$here/freebsd-write-test-vm.sh" "$payload/run.sh"
python3 - "$payload/boot.img" <<'EOF'
import struct
import sys

code = bytes.fromhex("FA31C08ED8BE167CBAF803AC84C07403EEEBF8F4EBFD") + b"BONK-BOOT-OK\r\n\0"
entry = bytes([0x80, 0, 0, 0, 0x0C, 0, 0, 0]) + struct.pack("<II", 2048, 2048)
sector = code.ljust(446, b"\0") + entry.ljust(64, b"\0") + b"\x55\xaa"
with open(sys.argv[1], "wb") as out:
    out.write(sector.ljust(2 * 1024 * 1024, b"\0"))
EOF
tar -C "$work/payload" --format=pax -cf "$work/payload.tar" bonk-write
rm -f "$work/key.img"
truncate -s 64M "$work/key.img"

python3 "$here/freebsd-vm.py" --image "$image" --arch "$arch" --payload "$work/payload.tar" \
  --script /bonk-write/run.sh --usb "$work/key.img" --run-limit 900

cmp -n "$(stat -c %s "$payload/boot.img")" "$work/key.img" "$payload/boot.img"
timeout 60 qemu-system-x86_64 -nographic -m 128 -snapshot -monitor none -nic none \
  -device usb-ehci,id=ehci -drive "if=none,id=key,format=raw,file=$work/key.img" \
  -device usb-storage,bus=ehci.0,drive=key,bootindex=0 < /dev/null > "$work/boot.log" 2>&1 || true
if grep -aq 'BONK-BOOT-OK' "$work/boot.log"; then
  echo "the key written on FreeBSD boots"
else
  cat "$work/boot.log"
  echo "the key written on FreeBSD does not boot" >&2
  exit 1
fi
