#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
set -euo pipefail

SCRIPT=$(realpath "$(dirname "$0")/release-tag.sh")
REAL_KEY=$(realpath "$(dirname "$0")/../../docs/security/bonk-release-key.asc")
PAST=20200101T000000!
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export GNUPGHOME="$work/gnupg" GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
mkdir -m 700 "$GNUPGHOME"
repo="$work/repo"
failures=0

new_key() {
  local name=$1 usage=$2 expire=$3
  shift 3
  gpg --batch --quiet --pinentry-mode loopback --passphrase '' "$@" \
    --quick-gen-key "$name <$name@example.invalid>" ed25519 "$usage" "$expire"
  gpg --batch --with-colons --list-secret-keys "$name@example.invalid" | awk -F: '/^fpr/ {print $10; exit}'
}

export_keys() {
  local file=$1
  shift
  mkdir -p "$(dirname "$file")"
  gpg --batch --armor --export "$@" > "$file"
}

commit() {
  git -C "$repo" add --all
  git -C "$repo" commit --quiet --allow-empty -m "$1"
  git -C "$repo" rev-parse HEAD
}

signed_tag() {
  git -C "$repo" "${@:4}" tag -s -u "$2" -m "$1" "$1" "$3"
}

check() {
  local name=$1 expected=$2 outcome
  shift 2
  if outcome=$(cd "$repo" && "$SCRIPT" "$@" 2>&1 > /dev/null); then
    outcome=accepted
  fi
  if [[ "$outcome" == *"$expected"* ]]; then
    echo "OK $name"
  else
    echo "ERROR $name: ${outcome:-refused without a message}, expected $expected"
    failures=$((failures + 1))
  fi
}

release=$(new_key release sign never)
other=$(new_key other sign never)
revoked=$(new_key revoked sign never)
expired=$(new_key expired sign 1d --faked-system-time "$PAST")
split=$(new_key split cert never)
gpg --batch --quiet --pinentry-mode loopback --passphrase '' --quick-add-key "$split" ed25519 sign never
printf '#!/bin/sh\nexec gpg --faked-system-time %s "$@"\n' "$PAST" > "$work/gpg-past"
chmod +x "$work/gpg-past"
real=$(gpg --batch --with-colons --show-keys "$REAL_KEY" | awk -F: '/^fpr/ {print $10; exit}')

git init --quiet --initial-branch=main "$repo"
git -C "$repo" config user.name Test
git -C "$repo" config user.email test@example.invalid
first=$(commit first)
export_keys "$repo/keys/release.asc" "$release"
export_keys "$repo/keys/both.asc" "$release" "$other"
export_keys "$repo/keys/valid.asc" "$revoked"
export_keys "$repo/keys/revoked.asc" "$revoked"
export_keys "$repo/keys/expired.asc" "$expired"
export_keys "$repo/keys/split.asc" "$split"
echo "not a key" > "$repo/keys/broken.asc"
{ cat "$REAL_KEY"; gpg --batch --armor --export "$release"; } > "$repo/keys/real.asc"
mkdir -p "$repo/docs/security"
cp "$repo/keys/real.asc" "$repo/docs/security/bonk-release-key.asc"
tip=$(commit keys)
git -C "$repo" switch --quiet --create side
side=$(commit side)
git -C "$repo" switch --quiet main
blob=$(git -C "$repo" rev-parse "$tip:keys/broken.asc")

signed_tag v1.0.0 "$release" "$tip"
signed_tag v1.0.1 "$release" "$first"
git -C "$repo" tag v1.0.2 "$tip"
git -C "$repo" tag -a -m v1.0.3 v1.0.3 "$tip"
signed_tag v1.0.4 "$other" "$tip"
signed_tag v1.0.5 "$release" "$side"
git -C "$repo" update-ref refs/tags/v2.0.0 "$(git -C "$repo" rev-parse refs/tags/v1.0.0)"
signed_tag v1.0.6 "$revoked" "$tip"
signed_tag v1.0.7 "$expired" "$tip" -c gpg.program="$work/gpg-past"
signed_tag v1.0.8 "$split" "$tip"
signed_tag v1.0.9 "$release" "$tip^{tree}"
signed_tag v1.0.10 "$release" "$blob"

sed 's/^:-----/-----/' "$GNUPGHOME/openpgp-revocs.d/$revoked.rev" | gpg --batch --quiet --import
export_keys "$repo/keys/revoked.asc" "$revoked"
git -C "$repo" update-ref refs/remotes/origin/main "$(commit revocation)"
git -C "$repo" switch --quiet --detach "$tip"

check "a tag signed by the release key on main" accepted v1.0.0 keys/release.asc "$release"
check "a tag signed by the release key on an older commit of main" accepted v1.0.1 keys/release.asc "$release"
check "a lightweight tag" "not an annotated tag" v1.0.2 keys/release.asc "$release"
check "an annotated tag without signature" "no valid signature" v1.0.3 keys/release.asc "$release"
check "a tag signed by a key absent from the key file" "no valid signature" v1.0.4 keys/release.asc "$release"
check "a tag signed by another key of the key file" "not by the release key" v1.0.4 keys/both.asc "$release"
check "a tag signed by the release key off main" "is not on origin/main" v1.0.5 keys/release.asc "$release"
check "a signed tag object under another name" "carries another name" v2.0.0 keys/release.asc "$release"
check "a tag signed by a key before its revocation" accepted v1.0.6 keys/valid.asc "$revoked"
check "a key revoked on main after the tagged commit" "revoked key" v1.0.6 keys/revoked.asc "$revoked"
check "a tag signed by an expired key" "expired key" v1.0.7 keys/expired.asc "$expired"
check "a tag signed by a signing subkey" accepted v1.0.8 keys/split.asc "$split"
check "a tag on a tree" "points to a tree, not a commit" v1.0.9 keys/release.asc "$release"
check "a tag on a blob" "points to a blob, not a commit" v1.0.10 keys/release.asc "$release"
check "a key file that holds no key" "cannot import the release key" v1.0.0 keys/broken.asc "$release"
check "a key file absent from main" "cannot import the release key" v1.0.0 keys/absent.asc "$release"
check "a missing tag" "not an annotated tag" v9.9.9 keys/release.asc "$release"
check "the published release key carries the pinned fingerprint" "not by the release key ${real:-absent}" v1.0.0
[ "$failures" -eq 0 ]
