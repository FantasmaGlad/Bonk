#!/usr/bin/env bash
set -euo pipefail

SCRIPT=$(realpath "$(dirname "$0")/release-tag.sh")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export GNUPGHOME="$work/gnupg" GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
mkdir -m 700 "$GNUPGHOME"
repo="$work/repo"
failures=0

new_key() {
  gpg --batch --quiet --pinentry-mode loopback --passphrase '' --quick-gen-key "$1 <$1@example.invalid>" ed25519 sign never
  gpg --batch --with-colons --list-secret-keys "$1@example.invalid" | awk -F: '/^fpr/ {print $10; exit}'
}

export_keys() {
  local file=$1
  shift
  gpg --batch --armor --export "$@" > "$file"
}

commit() {
  git -C "$repo" commit --quiet --allow-empty -m "$1"
  git -C "$repo" rev-parse HEAD
}

signed_tag() {
  git -C "$repo" tag -s -u "$2" -m "$1" "$1" "$3"
}

check() {
  local name=$1 expected=$2 tag=$3 key=$4 fingerprint=$5 outcome
  if outcome=$(cd "$repo" && "$SCRIPT" "$tag" "$key" "$fingerprint" 2>&1 > /dev/null); then
    outcome=accepted
  fi
  if [[ "$outcome" == *"$expected"* ]]; then
    echo "OK $name"
  else
    echo "ERROR $name: ${outcome:-refused without a message}, expected $expected"
    failures=$((failures + 1))
  fi
}

release=$(new_key release)
other=$(new_key other)
revoked=$(new_key revoked)
export_keys "$work/release.asc" "$release"
export_keys "$work/both.asc" "$release" "$other"

git init --quiet --initial-branch=main "$repo"
git -C "$repo" config user.name Test
git -C "$repo" config user.email test@example.invalid
first=$(commit first)
tip=$(commit second)
git -C "$repo" update-ref refs/remotes/origin/main "$tip"
git -C "$repo" switch --quiet --create side
side=$(commit side)

signed_tag v1.0.0 "$release" "$tip"
signed_tag v1.0.1 "$release" "$first"
git -C "$repo" tag v1.0.2 "$tip"
git -C "$repo" tag -a -m v1.0.3 v1.0.3 "$tip"
signed_tag v1.0.4 "$other" "$tip"
signed_tag v1.0.5 "$release" "$side"
git -C "$repo" update-ref refs/tags/v2.0.0 "$(git -C "$repo" rev-parse refs/tags/v1.0.0)"
signed_tag v1.0.6 "$revoked" "$tip"
export_keys "$work/valid.asc" "$revoked"
sed 's/^:-----/-----/' "$GNUPGHOME/openpgp-revocs.d/$revoked.rev" | gpg --batch --quiet --import
export_keys "$work/revoked.asc" "$revoked"

check "a tag signed by the release key on the tip of main" accepted v1.0.0 "$work/release.asc" "$release"
check "a tag signed by the release key on an older commit of main" accepted v1.0.1 "$work/release.asc" "$release"
check "a lightweight tag" "not an annotated tag" v1.0.2 "$work/release.asc" "$release"
check "an annotated tag without signature" "no valid signature" v1.0.3 "$work/release.asc" "$release"
check "a tag signed by a key absent from the key file" "no valid signature" v1.0.4 "$work/release.asc" "$release"
check "a tag signed by another key of the key file" "not by the release key" v1.0.4 "$work/both.asc" "$release"
check "a tag signed by the release key off main" "is not on origin/main" v1.0.5 "$work/release.asc" "$release"
check "a signed tag object under another name" "carries another name" v2.0.0 "$work/release.asc" "$release"
check "a tag signed by a key before its revocation" accepted v1.0.6 "$work/valid.asc" "$revoked"
check "a tag signed by a revoked key" "revoked key" v1.0.6 "$work/revoked.asc" "$revoked"
check "a missing tag" "not an annotated tag" v9.9.9 "$work/release.asc" "$release"
[ "$failures" -eq 0 ]
