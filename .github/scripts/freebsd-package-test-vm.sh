#!/bin/sh
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
set -e
until host -W 2 pkg.freebsd.org > /dev/null 2>&1; do sleep 2; done
ASSUME_ALWAYS_YES=yes pkg bootstrap > /dev/null
pkg add /bonk-package/bonk-[0-9]*.pkg
bonk --version
bonk explain E2001 > /dev/null
test -f /usr/local/share/applications/bonk.desktop
test -f /usr/local/share/applications/bonk-link.desktop
test -f /usr/local/share/icons/hicolor/scalable/apps/bonk.svg
man -w bonk-write
pkg delete -y bonk
test ! -e /usr/local/bin/bonk
pkg add /bonk-package/bonk-cli-*.pkg
bonk --version
