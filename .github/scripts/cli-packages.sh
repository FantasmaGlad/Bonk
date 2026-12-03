#!/usr/bin/env bash
set -euo pipefail

ARCHIVES=$(realpath "$1")
OUTPUT=$(realpath "$2")
VERSION=$3
PAGES=$(realpath "$4")
SUMMARY="Bonk without a window: bootable media writer, command line only"
URL=https://github.com/FantasmaGlad/Bonk
MAINTAINER="FantasmaGlad <193235053+FantasmaGlad@users.noreply.github.com>"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

for arch in x86_64 aarch64 i686; do
  archive=$(find "$ARCHIVES" -maxdepth 1 -name "bonk-cli-*-linux-$arch.tar.gz" | head -n 1)
  [ -n "$archive" ] || { echo "windowless archive missing: $arch"; exit 1; }
  source="$work/$arch"
  mkdir -p "$source"
  tar -xzf "$archive" -C "$source" --strip-components=1

  case "$arch" in x86_64) deb=amd64 ;; aarch64) deb=arm64 ;; i686) deb=i386 ;; esac
  root="$work/deb-$arch"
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

  # 32-bit x86 only gets the deb.
  [ "$arch" != i686 ] || continue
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
  rpmbuild --quiet -bb --target "$arch" --define "_topdir $work/rpm" "$work/bonk-cli.spec"
  find "$work/rpm/RPMS" -name '*.rpm' -exec mv -t "$OUTPUT" {} +
done

# pacman expects .PKGINFO first in the archive.
root="$work/pacman"
mkdir -p "$root"
install -Dm755 "$work/x86_64/bonk" "$root/usr/bin/bonk"
install -Dm644 "$work/x86_64/LICENSE" "$root/usr/share/licenses/bonk-cli/LICENSE"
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
arch = x86_64
license = MIT
conflict = bonk
provides = bonk=$VERSION
INFO
tar --zstd --owner=0 --group=0 --numeric-owner -C "$root" -cf "$OUTPUT/bonk-cli-$VERSION-1-x86_64.pkg.tar.zst" .PKGINFO usr
