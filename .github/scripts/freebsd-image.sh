#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
set -euo pipefail

if [ $# -ne 2 ]; then
  echo "usage: freebsd-image.sh <x86_64|i386> <qcow2 image to write>" >&2
  exit 2
fi
case "$1" in
  x86_64)
    url=https://download.freebsd.org/releases/VM-IMAGES/15.1-RELEASE/amd64/Latest/FreeBSD-15.1-RELEASE-amd64-ufs.qcow2.xz
    sha256=25ad16e9d0c037f40a43c6f3c474b5c1ba62eaf9204dbd7f034fdbffe2c3dae5 ;;
  i386)
    url=https://download.freebsd.org/releases/VM-IMAGES/14.4-RELEASE/i386/Latest/FreeBSD-14.4-RELEASE-i386-ufs.qcow2.xz
    sha256=fc58258a8f49689a59b9e3f954e7fbcc0391ba797bfc25aebb7704581ad7e638 ;;
  *)
    echo "no FreeBSD image for $1" >&2
    exit 2 ;;
esac
curl -fsSL --retry 3 --speed-limit 102400 --speed-time 60 -o "$2.xz" "$url"
echo "$sha256  $2.xz" | sha256sum -c -
xz -d -f "$2.xz"
