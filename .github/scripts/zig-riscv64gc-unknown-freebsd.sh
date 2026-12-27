#!/bin/sh
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
if [ "${1:-}" = ar ]; then
  shift
  exec python3 -m ziglang ar "$@"
fi
for argument; do
  shift
  case "$argument" in
    --target=* | -lkvm | -lmemstat | -lprocstat | -ldevstat) ;;
    *) set -- "$@" "$argument" ;;
  esac
done
exec python3 -m ziglang cc -target riscv64-freebsd.14.0 "$@"
