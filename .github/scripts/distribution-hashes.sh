#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
set -euo pipefail

test -f SHA256SUMS
files=$(find . -maxdepth 1 -type f ! -name SHA256SUMS ! -name SHA256SUMS-distribution ! -name '*.asc' -printf '%f\n' \
  | { grep -vxF -f <(awk '{print $2}' SHA256SUMS) || true; } | sort)
if [ -z "$files" ]; then
  echo "no distribution file outside SHA256SUMS" >&2
  exit 1
fi
sums=$(xargs -d '\n' sha256sum -- <<< "$files")
printf '%s\n' "$sums" > SHA256SUMS-distribution
