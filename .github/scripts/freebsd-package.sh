#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
set -euo pipefail

if [ $# -ne 4 ]; then
  echo "usage: PKG=<pkg executable> freebsd-package.sh <bonk or bonk-cli FreeBSD archive> <ABI processor> <manual pages folder> <output folder>" >&2
  exit 2
fi
archive=$1
abi=$2
manual=$3
output=$4
pkg=${PKG:-pkg}
assets=$(cd "$(dirname "$0")/../../crates/bonk/assets" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

name=$(basename "$archive" .tar.gz)
release=${name%-freebsd-*}
if [[ "$release" == bonk-cli-* ]]; then
  package=bonk-cli
  comment="Writes bootable images to USB drives, command line only"
else
  package=bonk
  comment="Writes bootable images to USB drives"
fi
version=${release#"$package"-}

tar -xzf "$archive" -C "$work"
stage="$work/stage/usr/local"
install -D -m 755 "$work/$name/bonk" "$stage/bin/bonk"
for file in LICENSE THIRD-PARTY-NOTICES.txt; do
  install -D -m 644 "$work/$name/$file" "$stage/share/licenses/$package/$file"
done
for page in "$manual"/*.1.gz; do
  install -D -m 644 "$page" "$stage/share/man/man1/${page##*/}"
done
if [ "$package" = bonk ]; then
  install -D -m 644 "$assets/bonk.desktop" "$stage/share/applications/bonk.desktop"
  install -D -m 644 "$assets/bonk-link.desktop" "$stage/share/applications/bonk-link.desktop"
  for icon in "$assets"/icons/*/bonk.*; do
    size=$(basename "$(dirname "$icon")")
    install -D -m 644 "$icon" "$stage/share/icons/hicolor/$size/apps/${icon##*/}"
  done
fi

cat > "$work/manifest.ucl" <<MANIFEST
name: "$package"
version: "${version//-/.}"
origin: "sysutils/$package"
comment: "$comment"
desc: "Writes bootable images to USB drives and external disks, checks them and reports what the drive holds."
www: "https://bonk-os.app"
maintainer: "security@bonk-os.app"
prefix: "/usr/local"
abi: "FreeBSD:*:$abi"
licenselogic: "single"
licenses: ["MIT"]
annotations: { FreeBSD_version: "1400000" }
MANIFEST
(cd "$work/stage" && find . -type f | sed 's|^\.|@(root,wheel,) |' | sort) > "$work/plist"
"$pkg" create -M "$work/manifest.ucl" -r "$work/stage" -p "$work/plist" -o "$work/out"
mkdir -p "$output"
mv "$work/out/$package-${version//-/.}.pkg" "$output/$name.pkg"
echo "$output/$name.pkg"
