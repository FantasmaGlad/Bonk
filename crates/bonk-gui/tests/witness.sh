#!/bin/sh
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
echo "$*" >> "$0.log"
case $1 in
  config) exit 0 ;;
  *) exec sleep 60 ;;
esac
