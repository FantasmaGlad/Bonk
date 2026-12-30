#!/bin/sh
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
echo "$*" >> "$0.log"
case $* in
  *--proxy-is-tor*) exit 1 ;;
  *) exec sleep 60 ;;
esac
