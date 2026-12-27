#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
set -euo pipefail

TAG=${1:?usage: release-tag.sh <tag> [<key path on main> <fingerprint>]}
KEY=${2:-docs/security/bonk-release-key.asc}
FINGERPRINT=${3:-9F67B75803CE75260FB0D8952F20472E7865EDF1}
MAIN=refs/remotes/origin/main

fail() {
  echo "ERROR: $TAG: $1" >&2
  exit 1
}

annotated() {
  local target
  [ "$(git cat-file -t "refs/tags/$TAG" 2> /dev/null)" = tag ] || fail "not an annotated tag"
  [ "$(git for-each-ref --format='%(tag)' "refs/tags/$TAG")" = "$TAG" ] || fail "the tag object carries another name"
  target=$(git cat-file -t "refs/tags/$TAG^{}")
  [ "$target" = commit ] || fail "the tag points to a $target, not a commit"
}

keyring() {
  GNUPGHOME=$(mktemp -d)
  export GNUPGHOME
  trap 'rm -rf "$GNUPGHOME"' EXIT
  git show "$MAIN:$KEY" | gpg --batch --quiet --import || fail "cannot import the release key $KEY from origin/main"
}

field() {
  awk -v word="$1" -v n="$2" '$1 == "[GNUPG:]" && $2 == word {print $n}'
}

signed() {
  local status verified=yes good key primary
  status=$(git verify-tag --raw "refs/tags/$TAG" 2>&1) || verified=no
  if grep -q '^\[GNUPG:\] REVKEYSIG ' <<< "$status"; then
    fail "signed by a revoked key"
  fi
  if grep -qE '^\[GNUPG:\] (EXPKEYSIG|EXPSIG) ' <<< "$status"; then
    fail "signed by an expired key or with an expired signature"
  fi
  [ "$verified" = yes ] || fail "no valid signature by a key of $KEY"
  good=$(field GOODSIG 3 <<< "$status")
  key=$(field VALIDSIG 3 <<< "$status")
  primary=$(field VALIDSIG 12 <<< "$status")
  [[ -n "$good" && "$good" = "${key: -16}" ]] || fail "no single good signature"
  [ "$primary" = "$FINGERPRINT" ] || fail "signed by ${primary:-an unknown key}, not by the release key $FINGERPRINT"
}

on_main() {
  git merge-base --is-ancestor "refs/tags/$TAG^{commit}" "$MAIN" \
    || fail "commit $(git rev-parse "refs/tags/$TAG^{commit}") is not on origin/main"
}

annotated
keyring
signed
on_main
echo "$TAG: annotated, signed by $FINGERPRINT, on origin/main"
