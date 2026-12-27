#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
set -euo pipefail

if [ $# -ne 2 ]; then
  echo "usage: SOURCE_DATE_EPOCH=<seconds> seal-deb.sh <package tree with its DEBIAN folder> <output .deb>" >&2
  exit 2
fi
: "${SOURCE_DATE_EPOCH:?}"
tree=$1
output=$2
(cd "$tree" && find . -path ./DEBIAN -prune -o -type f -printf '%P\0' | LC_ALL=C sort -z | xargs -0 md5sum) > "$tree/DEBIAN/md5sums"
chmod 644 "$tree/DEBIAN/md5sums"
dpkg-deb --root-owner-group -Zxz --build "$tree" "$output" > /dev/null
