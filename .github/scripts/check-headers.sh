#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
set -euo pipefail

root=$(git rev-parse --show-toplevel)
status=0
missing=$(git -C "$root" grep -L -E '^(//|#|;) SPDX-License-Identifier' -- '*.rs' '*.kt' '*.kts' '*.py' '*.sh' '*.ps1' '*.yml' '*.s' '*.iss') || status=$?
if [ "$status" -gt 1 ]; then exit "$status"; fi
if [ -n "$missing" ]; then
  printf 'source files without their license header:\n%s\n' "$missing" >&2
  exit 1
fi
