#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
set -euo pipefail

if [ $# -ne 2 ]; then
  echo "usage: check-licenses.sh <executable> <THIRD-PARTY-NOTICES.txt>" >&2
  exit 2
fi
printed=$(mktemp)
trap 'rm -f "$printed"' EXIT
"$1" licenses > "$printed"
tail -c "$(($(wc -c < "$2")))" "$printed" | cmp - "$2"
