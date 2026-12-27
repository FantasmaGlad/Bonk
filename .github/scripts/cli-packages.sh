#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
set -euo pipefail

ARCHIVES=$(realpath "$1")
OUTPUT=$(realpath "$2")
VERSION=$3
PAGES=$(realpath "$4")
COMPLETIONS=$(realpath "$5")
SCRIPTS=$(realpath "$(dirname "$0")")
TARGETS="$SCRIPTS/../targets.json"
SUMMARY="Writes bootable images to USB drives and burns discs, command line only"
DESCRIPTION="Bonk writes a bootable image to a USB drive or an external disk, then reads
the drive back and compares it with the image. It also burns images to CD,
DVD and BD. The system disk of the computer is never offered or written, and
the identity of the drive is checked again right before the write.

An image comes from the signed catalog, downloaded from the address its
publisher gives and checked against its hash, or from a local file: an ISO or
raw image, compressed or not, or a virtual machine disk. The commands that
read or write a drive have a JSON output for scripts.

This package holds the bonk command alone, linked statically, without a window
or graphics libraries. A write runs as root, or without root through UDisks2
and polkit. It replaces the bonk package, which holds the window too."
URL=https://bonk-os.app
MAINTAINER="FantasmaGlad <193235053+FantasmaGlad@users.noreply.github.com>"
SOURCE_DATE_EPOCH=$("$SCRIPTS/package-docs.py" epoch)
export SOURCE_DATE_EPOCH
umask 022
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

unpack() {
  local arch=$1 archive
  archive=$(find "$ARCHIVES" -maxdepth 1 -name "bonk-cli-*-linux-$arch.tar.gz" | head -n 1)
  [ -n "$archive" ] || { echo "windowless archive missing: $arch"; exit 1; }
  mkdir -p "$work/$arch"
  tar -xzf "$archive" -C "$work/$arch" --strip-components=1
}

install_common() {
  local source=$1 root=$2 zsh=$3
  install -Dm755 "$source/bonk" "$root/usr/bin/bonk"
  install -Dm644 -t "$root/usr/share/man/man1" "$PAGES"/*.1.gz
  install -Dm644 "$COMPLETIONS/bash/bonk" "$root/usr/share/bash-completion/completions/bonk"
  install -Dm644 "$COMPLETIONS/zsh/_bonk" "$root/usr/share/zsh/$zsh/_bonk"
  install -Dm644 "$COMPLETIONS/fish/bonk.fish" "$root/usr/share/fish/vendor_completions.d/bonk.fish"
}

build_deb() {
  local source=$1 deb=$2 root="$work/deb-$2"
  install_common "$source" "$root" vendor-completions
  "$SCRIPTS/package-docs.py" debian bonk-cli "$root/usr/share/doc/bonk-cli"
  install -Dm644 -t "$root/usr/share/doc/bonk-cli" "$source/THIRD-PARTY-NOTICES.txt"
  install -Dm644 "$SCRIPTS/../lintian/bonk-cli" "$root/usr/share/lintian/overrides/bonk-cli"
  mkdir "$root/DEBIAN"
  cat > "$root/DEBIAN/control" <<CONTROL
Package: bonk-cli
Version: $VERSION-1
Architecture: $deb
Maintainer: $MAINTAINER
Installed-Size: $(du -sk --apparent-size "$root/usr" | cut -f1)
Section: utils
Priority: optional
Homepage: https://bonk-os.app
Provides: bonk
Conflicts: bonk
Replaces: bonk
Description: $SUMMARY
$(sed -e 's/^$/./' -e 's/^/ /' <<< "$DESCRIPTION")
CONTROL
  "$SCRIPTS/seal-deb.sh" "$root" "$OUTPUT/bonk-cli_$VERSION-1_$deb.deb"
}

build_rpm() {
  local source=$1 rpm=$2 root="$work/rpm-$2"
  install_common "$source" "$root" site-functions
  install -Dm644 -t "$root/usr/share/licenses/bonk-cli" "$source/LICENSE" "$source/THIRD-PARTY-NOTICES.txt"
  cat > "$work/bonk-cli.spec" <<SPEC
%global debug_package %{nil}
%global __os_install_post %{nil}
Name: bonk-cli
Version: $VERSION
Release: 1
Summary: $SUMMARY
License: MIT
URL: $URL
AutoReqProv: no
Provides: bonk = $VERSION
Conflicts: bonk

%description
$DESCRIPTION

%install
cp -a $root/. %{buildroot}/

%files
/usr/bin/bonk
%license /usr/share/licenses/bonk-cli/LICENSE
%license /usr/share/licenses/bonk-cli/THIRD-PARTY-NOTICES.txt
/usr/share/man/man1/*.1.gz
/usr/share/bash-completion/completions/bonk
/usr/share/zsh/site-functions/_bonk
/usr/share/fish/vendor_completions.d/bonk.fish
SPEC
  rpmbuild --quiet -bb --target "$rpm" --define "_topdir $work/rpm" --define "_buildhost localhost" \
    --define "use_source_date_epoch_as_buildtime 1" --define "clamp_mtime_to_source_date_epoch 1" "$work/bonk-cli.spec"
  find "$work/rpm/RPMS" -name '*.rpm' -exec mv -t "$OUTPUT" {} +
}

build_pacman() {
  local source=$1 arch=$2 root="$work/pacman-$2"
  install_common "$source" "$root" site-functions
  install -Dm644 -t "$root/usr/share/licenses/bonk-cli" "$source/LICENSE" "$source/THIRD-PARTY-NOTICES.txt"
  cat > "$root/.PKGINFO" <<INFO
pkgname = bonk-cli
pkgbase = bonk-cli
pkgver = $VERSION-1
pkgdesc = $SUMMARY
url = $URL
builddate = $SOURCE_DATE_EPOCH
packager = $MAINTAINER
size = $(du -sb "$root/usr" | cut -f1)
arch = $arch
license = MIT
conflict = bonk
provides = bonk=$VERSION
INFO
  tar --zstd --owner=root:0 --group=root:0 --sort=name --mtime="@$SOURCE_DATE_EPOCH" -C "$root" -cf "$OUTPUT/bonk-cli-$VERSION-1-$arch.pkg.tar.zst" .PKGINFO usr
}

packaged=$(jq -r '.[] | select(.deb) | [(.name | ltrimstr("linux-") | rtrimstr("-musl")), .deb, (.rpm // ""), (.pacman // "")] | join("|")' "$TARGETS")
while IFS='|' read -r arch deb rpm pacman; do
  unpack "$arch"
  build_deb "$work/$arch" "$deb"
  if [ -n "$rpm" ]; then build_rpm "$work/$arch" "$rpm"; fi
  if [ -n "$pacman" ]; then build_pacman "$work/$arch" "$pacman"; fi
done <<< "$packaged"
