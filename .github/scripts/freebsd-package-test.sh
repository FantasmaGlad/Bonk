#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
set -euo pipefail

if [ $# -ne 4 ]; then
  echo "usage: freebsd-package-test.sh <folder of bonk and bonk-cli .pkg> <FreeBSD VM image> <work dir> <x86_64|i386>" >&2
  exit 2
fi
packages=$1
image=$2
work=$3
arch=$4
here=$(cd "$(dirname "$0")" && pwd)

payload="$work/payload/bonk-package"
mkdir -p "$payload"
cp "$packages"/*.pkg "$payload/"
cp "$here/freebsd-package-test-vm.sh" "$payload/run.sh"
tar -C "$work/payload" --format=pax -cf "$work/payload.tar" bonk-package
python3 "$here/freebsd-vm.py" --image "$image" --arch "$arch" --payload "$work/payload.tar" \
  --script /bonk-package/run.sh --network --run-limit 1200
