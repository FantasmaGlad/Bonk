#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
set -euo pipefail

if [ $# -ne 1 ]; then
  echo "usage: pkg-tool.sh <install prefix>" >&2
  exit 2
fi
VERSION=2.9.4
SHA256=a565406cbf7e9290f2bb3c2fd3c1ada9084a8064241527c8f4a1fd98a894f118
prefix=$1
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

curl -fsSL "https://github.com/freebsd/pkg/archive/refs/tags/$VERSION.tar.gz" -o "$work/pkg.tar.gz"
echo "$SHA256  $work/pkg.tar.gz" | sha256sum --check --quiet
mkdir "$work/src" "$work/build"
tar -xzf "$work/pkg.tar.gz" -C "$work/src" --strip-components=1
(
  cd "$work/build"
  "$work/src/configure" --prefix="$prefix" --with-libarchive.pc --with-openssl.pc > /dev/null
  make -j"$(nproc)" > /dev/null
  make install > /dev/null
)
"$prefix/sbin/pkg" --version
