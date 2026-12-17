#!/usr/bin/env bash
set -euo pipefail

TAG=${1:?usage: release-tag.sh <tag> [<key file> <fingerprint>]}
KEY=${2:-docs/security/bonk-release-key.asc}
FINGERPRINT=${3:-9F67B75803CE75260FB0D8952F20472E7865EDF1}

fail() {
  echo "ERROR: $TAG: $1" >&2
  exit 1
}

annotated() {
  [ "$(git cat-file -t "refs/tags/$TAG" 2> /dev/null)" = tag ] || fail "not an annotated tag"
  [ "$(git for-each-ref --format='%(tag)' "refs/tags/$TAG")" = "$TAG" ] || fail "the tag object carries another name"
}

keyring() {
  GNUPGHOME=$(mktemp -d)
  export GNUPGHOME
  trap 'rm -rf "$GNUPGHOME"' EXIT
  gpg --batch --quiet --import "$KEY" || fail "cannot import the release key from $KEY"
}

signed() {
  local status verified=yes signer
  status=$(git verify-tag --raw "refs/tags/$TAG" 2>&1) || verified=no
  if grep -q '^\[GNUPG:\] REVKEYSIG ' <<< "$status"; then
    fail "signed by a revoked key"
  fi
  [ "$verified" = yes ] || fail "no valid signature by a key of $KEY"
  signer=$(awk '$1 == "[GNUPG:]" && $2 == "VALIDSIG" {print $12}' <<< "$status")
  [ "$signer" = "$FINGERPRINT" ] || fail "signed by ${signer:-an unknown key}, not by the release key $FINGERPRINT"
}

on_main() {
  git merge-base --is-ancestor "refs/tags/$TAG^{commit}" refs/remotes/origin/main \
    || fail "commit $(git rev-parse "refs/tags/$TAG^{commit}") is not on origin/main"
}

annotated
keyring
signed
on_main
echo "$TAG: annotated, signed by $FINGERPRINT, on origin/main"
