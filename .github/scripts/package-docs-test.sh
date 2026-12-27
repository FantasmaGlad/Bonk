#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
set -euo pipefail

SCRIPT=$(realpath "$(dirname "$0")/package-docs.py")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() {
  echo "ERROR: $1" >&2
  exit 1
}

for package in bonk bonk-cli; do
  "$SCRIPT" debian "$package" "$work/$package"
  gzip -dc "$work/$package/changelog.Debian.gz" > "$work/changelog"
  warnings=$(dpkg-parsechangelog -l "$work/changelog" --all 2>&1 > "$work/parsed")
  [ -z "$warnings" ] || fail "$package: $warnings"
  [ "$(sed -n 's/^Source: //p' "$work/parsed")" = "$package" ] || fail "$package: another source"
  [ "$(sed -n 's/^Timestamp: //p' "$work/parsed")" = "$("$SCRIPT" epoch)" ] || fail "$package: another date"
  grep -q '^License: Expat$' "$work/$package/copyright" || fail "$package: no license"
done
version=$(dpkg-parsechangelog -l "$work/changelog" -S Version)
"$SCRIPT" check-tag "v${version%-*}"
if "$SCRIPT" check-tag "v${version%-*}.1" 2> "$work/refusal"; then fail "a tag without its release is accepted"; fi
grep -q 'opens with release' "$work/refusal" || fail "$(cat "$work/refusal")"
copy="$work/copy"
mkdir -p "$copy/.github/scripts" "$copy/crates/bonk/assets"
cp "$SCRIPT" "$copy/.github/scripts/"
sed 's/date="[^"]*"/date="2026-12-01"/' "$(dirname "$SCRIPT")/../../crates/bonk/assets/app.bonk_os.bonk.metainfo.xml" \
  > "$copy/crates/bonk/assets/app.bonk_os.bonk.metainfo.xml"
if "$copy/.github/scripts/package-docs.py" epoch 2> "$work/refusal"; then fail "two releases at the same moment are accepted"; fi
grep -q 'not later than' "$work/refusal" || fail "$(cat "$work/refusal")"
echo "OK changelog, copyright, dates and tag check"
