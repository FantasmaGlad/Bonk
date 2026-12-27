#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
set -euo pipefail

if [ $# -ne 1 ]; then
  echo "usage: ANDROID_HOME=<sdk> android-start-test.sh <x86_64 or universal APK>" >&2
  exit 2
fi
apk=$1
image="system-images;android-36;google_apis_ps16k;x86_64"
package=app.bonkos.bonk
port=${PORT:-5590}
work=$(mktemp -d)
export ANDROID_AVD_HOME="$work"
adb="$ANDROID_HOME/platform-tools/adb"
device=("$adb" -s "emulator-$port")

finish() {
  timeout 20 "${device[@]}" emu kill > /dev/null 2>&1 || true
  if [ -n "${emulator:-}" ]; then
    timeout 30 tail --pid="$emulator" -f /dev/null || kill -9 "$emulator" || true
  fi
  rm -rf "$work"
}
trap finish EXIT
trap 'echo "ERROR: line $LINENO: $BASH_COMMAND" >&2' ERR

fail() {
  echo "ERROR: $1" >&2
  {
    echo "in front: $(front)"
    "${device[@]}" logcat -d -b crash
    "${device[@]}" logcat -d -b main,system | grep -F "$package" | tail -n 60
  } >&2 || true
  exit 1
}

within() {
  local seconds=$1
  shift
  for _ in $(seq "$seconds"); do
    if "$@" 2> /dev/null; then return 0; fi
    kill -0 "$emulator" 2> /dev/null || return 1
    sleep 1
  done
  return 1
}

booted() { [ "$("${device[@]}" shell getprop sys.boot_completed | tr -d '\r')" = 1 ]; }
paged() { page=$("${device[@]}" shell getconf PAGE_SIZE | tr -d '\r') && [ -n "$page" ]; }
cleared() { "${device[@]}" logcat -G 16M && "${device[@]}" logcat -c; }
installed() { "${device[@]}" install -r "$apk" > "$work/install.log" 2>&1; }
front() { "${device[@]}" shell dumpsys activity activities | sed -n 's/.*topResumedActivity=.* \([^ ]*\)\/.*/\1/p'; }
home() { [[ "$(front)" == *launcher* ]]; }
shown() { [ "$(front)" = "$package" ]; }
stays() {
  for _ in $(seq "$1"); do
    shown || return 1
    sleep 1
  done
}
start() {
  "${device[@]}" shell am start -W -n "$package/.MainActivity" > /dev/null
  within 60 shown && stays 10
}

echo no | "$ANDROID_HOME/cmdline-tools/latest/bin/avdmanager" --silent create avd --name start --package "$image" > /dev/null
"$ANDROID_HOME/emulator/emulator" -avd start -port "$port" -memory 4096 -no-window -no-audio -no-boot-anim -no-snapshot \
  -gpu swiftshader_indirect > "$work/emulator.log" 2>&1 &
emulator=$!
within 300 booted || { cat "$work/emulator.log" >&2; fail "the emulator did not start"; }
within 30 paged || fail "the device does not answer"
[ "$page" = 16384 ] || fail "memory pages of $page bytes, 16384 expected"
within 60 installed || fail "the application was not installed: $(cat "$work/install.log")"
within 120 home || fail "the home screen did not come"
within 30 cleared || fail "the log of the device cannot be cleared"
start || fail "the application does not stay on the screen, $(front) does"
log=$("${device[@]}" logcat -d -b main,system,crash)
if grep -q "PageSizeMismatchDialog for package $package" <<< "$log"; then
  fail "Android warns that the libraries are not made for 16 KiB pages"
fi
if grep -qE "Process: $package,|>>> $package <<<" <<< "$log"; then fail "the application crashed"; fi
echo "OK $(basename "$apk"): starts on Android 16 with memory pages of 16 KiB"
