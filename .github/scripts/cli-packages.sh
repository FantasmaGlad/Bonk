#!/usr/bin/env bash
set -euo pipefail

ARCHIVES=$(realpath "$1")
OUTPUT=$(realpath "$2")
VERSION=$3
PAGES=$(realpath "$4")
TARGETS="$(dirname "$0")/../targets.json"
SUMMARY="Bonk without a window: bootable media writer, command line only"
URL=https://github.com/FantasmaGlad/Bonk
MAINTAINER="FantasmaGlad <193235053+FantasmaGlad@users.noreply.github.com>"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

unpack() {
  local arch=$1 archive
  archive=$(find "$ARCHIVES" -maxdepth 1 -name "bonk-cli-*-linux-$arch.tar.gz" | head -n 1)
  [ -n "$archive" ] || { echo "windowless archive missing: $arch"; exit 1; }
  mkdir -p "$work/$arch"
  tar -xzf "$archive" -C "$work/$arch" --strip-components=1
}

build_deb() {
  local source=$1 deb=$2 root="$work/deb-$2"
  mkdir -p "$root/DEBIAN" "$root/usr/bin" "$root/usr/share/doc/bonk-cli"
  install -m 755 "$source/bonk" "$root/usr/bin/bonk"
  install -m 644 "$source/LICENSE" "$root/usr/share/doc/bonk-cli/copyright"
  install -Dm644 -t "$root/usr/share/man/man1" "$PAGES"/*.1.gz
  cat > "$root/DEBIAN/control" <<CONTROL
Package: bonk-cli
Version: $VERSION-1
Architecture: $deb
Maintainer: $MAINTAINER
Section: admin
Priority: optional
Homepage: https://bonk-os.app
Provides: bonk
Conflicts: bonk
Replaces: bonk
Description: $SUMMARY
CONTROL
  dpkg-deb --root-owner-group --build "$root" "$OUTPUT/bonk-cli_$VERSION-1_$deb.deb" > /dev/null
}

build_rpm() {
  local source=$1 rpm=$2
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
$SUMMARY.

%install
install -Dm755 $source/bonk %{buildroot}/usr/bin/bonk
install -Dm644 $source/LICENSE %{buildroot}/usr/share/licenses/bonk-cli/LICENSE
install -Dm644 -t %{buildroot}/usr/share/man/man1 $PAGES/*.1.gz

%files
/usr/bin/bonk
/usr/share/licenses/bonk-cli/LICENSE
/usr/share/man/man1/*.1.gz
SPEC
  rpmbuild --quiet -bb --target "$rpm" --define "_topdir $work/rpm" "$work/bonk-cli.spec"
  find "$work/rpm/RPMS" -name '*.rpm' -exec mv -t "$OUTPUT" {} +
}

# pacman expects .PKGINFO first in the archive.
build_pacman() {
  local source=$1 arch=$2 root="$work/pacman-$2"
  install -Dm755 "$source/bonk" "$root/usr/bin/bonk"
  install -Dm644 "$source/LICENSE" "$root/usr/share/licenses/bonk-cli/LICENSE"
  install -Dm644 -t "$root/usr/share/man/man1" "$PAGES"/*.1.gz
  cat > "$root/.PKGINFO" <<INFO
pkgname = bonk-cli
pkgbase = bonk-cli
pkgver = $VERSION-1
pkgdesc = $SUMMARY
url = $URL
builddate = $(date +%s)
packager = $MAINTAINER
size = $(du -sb "$root/usr" | cut -f1)
arch = $arch
license = MIT
conflict = bonk
provides = bonk=$VERSION
INFO
  tar --zstd --owner=0 --group=0 --numeric-owner -C "$root" -cf "$OUTPUT/bonk-cli-$VERSION-1-$arch.pkg.tar.zst" .PKGINFO usr
}

# One line per windowless Linux target of the table; "|" keeps empty fields in place.
packaged=$(jq -r '.[] | select(.deb) | [(.name | ltrimstr("linux-") | rtrimstr("-musl")), .deb, (.rpm // ""), (.pacman // "")] | join("|")' "$TARGETS")
while IFS='|' read -r arch deb rpm pacman; do
  unpack "$arch"
  build_deb "$work/$arch" "$deb"
  if [ -n "$rpm" ]; then build_rpm "$work/$arch" "$rpm"; fi
  if [ -n "$pacman" ]; then build_pacman "$work/$arch" "$pacman"; fi
done <<< "$packaged"
