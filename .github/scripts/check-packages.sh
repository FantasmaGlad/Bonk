#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
set -euo pipefail

if [ $# -ne 1 ]; then
  echo "usage: check-packages.sh <folder of .deb, .rpm and .pkg.tar.zst packages>" >&2
  exit 2
fi
folder=$1
here=$(cd "$(dirname "$0")" && pwd)
METAINFO=usr/share/metainfo/app.bonk_os.bonk.metainfo.xml
COMMON=(
  usr/bin/bonk
  usr/share/man/man1/bonk-write.1.gz
  usr/share/bash-completion/completions/bonk
  usr/share/fish/vendor_completions.d/bonk.fish
)
WINDOW=(
  "$METAINFO"
  usr/share/applications/bonk.desktop
  usr/share/applications/bonk-link.desktop
  usr/share/icons/hicolor/256x256/apps/bonk.png
  usr/share/icons/hicolor/scalable/apps/bonk.svg
)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() {
  echo "ERROR: $1" >&2
  exit 1
}

contents() {
  case "$1" in
    *.deb) dpkg-deb --fsys-tarfile "$1" | tar -t ;;
    *.rpm) rpm -qlp "$1" ;;
    *) tar --zstd -tf "$1" ;;
  esac | sed -e 's|^\./||' -e 's|^/||' > "$work/contents"
}

check_contents() {
  local package=$1 file name=bonk expected=("${COMMON[@]}")
  if [[ "${package##*/}" == bonk-cli* ]]; then name=bonk-cli; fi
  contents "$package"
  case "$package" in
    *.deb) expected+=(usr/share/zsh/vendor-completions/_bonk "usr/share/doc/$name/THIRD-PARTY-NOTICES.txt") ;;
    *) expected+=(usr/share/zsh/site-functions/_bonk "usr/share/licenses/$name/THIRD-PARTY-NOTICES.txt") ;;
  esac
  if [ "$name" = bonk-cli ]; then
    if grep -qxF "$METAINFO" "$work/contents"; then fail "$package: holds the metainfo of the window"; fi
  else
    expected+=("${WINDOW[@]}")
  fi
  for file in "${expected[@]}"; do
    grep -qxF "$file" "$work/contents" || fail "$package: $file missing"
  done
}

check_deb() {
  local package=$1 name file tree="$work/tree"
  rm -rf "$tree"
  dpkg-deb --raw-extract "$package" "$tree"
  name=$(dpkg-deb --field "$package" Package)
  "$here/package-docs.py" debian "$name" "$work/docs"
  for file in changelog.Debian.gz copyright; do
    cmp <(gzip -dcf "$work/docs/$file") <(gzip -dcf "$tree/usr/share/doc/$name/$file") || fail "$package: another $file"
  done
  gzip -dc "$work/docs/changelog.Debian.gz" > "$work/changelog"
  dpkg-parsechangelog -l "$work/changelog" > /dev/null
  (cd "$tree" && md5sum --check --quiet --strict DEBIAN/md5sums)
  if [ -e "$tree/$METAINFO" ]; then
    appstreamcli validate-tree --no-net --strict "$tree"
    desktop-file-validate "$tree"/usr/share/applications/*.desktop
  fi
  lintian --fail-on error,warning "$package"
}

shopt -s nullglob
packages=("$folder"/*.deb "$folder"/*.rpm "$folder"/*.pkg.tar.zst)
[ ${#packages[@]} -gt 0 ] || fail "no package in $folder"
for package in "${packages[@]}"; do
  echo "$package"
  check_contents "$package"
  case "$package" in
    *.deb) check_deb "$package" ;;
    *.rpm) rpmlint --strict --config "$here/../rpmlint.toml" "$package" ;;
  esac
done
