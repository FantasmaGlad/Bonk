#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
# Usage: archlinuxarm-image.sh <image name>
# Arch Linux publishes no aarch64 image: the Arch Linux ARM root filesystem, checked against its build key.
set -euo pipefail

ROOTFS=http://os.archlinuxarm.org/os/ArchLinuxARM-aarch64-latest.tar.gz
KEY=68B3537F39A313B3E574D06777193F152BDBE6A6
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

curl -fsSL --retry 3 -o "$work/rootfs.tar.gz" "$ROOTFS"
curl -fsSL --retry 3 -o "$work/rootfs.tar.gz.sig" "$ROOTFS.sig"
export GNUPGHOME="$work/gnupg"
mkdir -m 700 "$GNUPGHOME"
gpg --batch --quiet --import "$(dirname "$0")/../arch/archlinuxarm.asc"
gpg --batch --status-fd 1 --verify "$work/rootfs.tar.gz.sig" "$work/rootfs.tar.gz" 2> /dev/null \
  | grep -q "^\[GNUPG:\] VALIDSIG $KEY "
docker import "$work/rootfs.tar.gz" "$1" > /dev/null
