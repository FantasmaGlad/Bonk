#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
# Usage: archriscv-image.sh <image name>
# Arch Linux publishes no riscv64 image and the Arch Linux RISC-V root filesystem is unsigned: a dated one, by its hash.
set -euo pipefail

ROOTFS=https://archriscv.felixc.at/images/archriscv-2026-08-27.tar.zst
SHA256=a2045c8b62232db2f60d8e4db610dbb5d9e12856dab0ba08634ad3d7cb7ad498
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

curl -fsSL --retry 3 -o "$work/rootfs.tar.zst" "$ROOTFS"
echo "$SHA256  $work/rootfs.tar.zst" | sha256sum --check --quiet
zstd -dc "$work/rootfs.tar.zst" | docker import --platform linux/riscv64 - "$1" > /dev/null
