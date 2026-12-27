#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
set -euo pipefail

SCRIPT=$(realpath "$(dirname "$0")/distribution-hashes.sh")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
failures=0

report() {
  if [ "$2" = "$3" ]; then
    echo "OK $1"
  else
    echo "ERROR $1: $2, expected $3"
    failures=$((failures + 1))
  fi
}

release() {
  local dir
  dir=$(mktemp -d "$work/case.XXXX")
  printf 'binary\n' > "$dir/bonk.zip"
  printf 'manifest\n' > "$dir/bonk.rb"
  printf 'manifest two\n' > "$dir/bonk app.json"
  printf 'signature\n' > "$dir/SHA256SUMS.asc"
  (cd "$dir" && sha256sum bonk.zip > SHA256SUMS)
  echo "$dir"
}

listed() {
  awk '{sub(/^[0-9a-f]+  /, ""); print}' "$1/SHA256SUMS-distribution" | paste -sd ' ' -
}

dir=$(release)
(cd "$dir" && "$SCRIPT")
report "only the files outside SHA256SUMS" "$(listed "$dir")" "bonk app.json bonk.rb"
report "the hashes check" "$(cd "$dir" && sha256sum --check --strict --quiet SHA256SUMS-distribution && echo checked)" checked

dir=$(release)
printf 'stale\n' > "$dir/SHA256SUMS-distribution"
(cd "$dir" && "$SCRIPT")
report "a list left by an earlier run" "$(listed "$dir")" "bonk app.json bonk.rb"

for _ in $(seq 50); do
  dir=$(release)
  (cd "$dir" && "$SCRIPT")
  if ! (cd "$dir" && sha256sum --check --strict --quiet SHA256SUMS-distribution); then
    break
  fi
done
report "the list never names itself" "$(listed "$dir")" "bonk app.json bonk.rb"

dir=$(release)
rm "$dir/bonk.rb" "$dir/bonk app.json"
outcome=listed
(cd "$dir" && "$SCRIPT" 2> /dev/null) || outcome=refused
report "no distribution file" "$outcome" refused

dir=$(release)
rm "$dir/SHA256SUMS"
outcome=listed
(cd "$dir" && "$SCRIPT" 2> /dev/null) || outcome=refused
report "no SHA256SUMS" "$outcome" refused

[ "$failures" -eq 0 ]
