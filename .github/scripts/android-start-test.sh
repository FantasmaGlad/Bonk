#!/usr/bin/env bash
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
  "${device[@]}" emu kill > /dev/null 2>&1 || true
  wait || true
  rm -rf "$work"
}
trap finish EXIT

fail() {
  echo "ERROR: $1" >&2
  "${device[@]}" logcat -d -t 80 >&2 || true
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
installed() { "${device[@]}" install -r "$apk" > /dev/null; }
shown() { grep -q "topResumedActivity=.* $package/" <<< "$("${device[@]}" shell dumpsys activity activities)"; }

echo no | "$ANDROID_HOME/cmdline-tools/latest/bin/avdmanager" --silent create avd --name start --package "$image" > /dev/null
"$ANDROID_HOME/emulator/emulator" -avd start -port "$port" -memory 2560 -no-window -no-audio -no-boot-anim -no-snapshot \
  -gpu swiftshader_indirect > "$work/emulator.log" 2>&1 &
emulator=$!
within 300 booted || { cat "$work/emulator.log" >&2; fail "the emulator did not start"; }
page=$("${device[@]}" shell getconf PAGE_SIZE | tr -d '\r')
[ "$page" = 16384 ] || fail "memory pages of $page bytes, 16384 expected"
within 60 installed || fail "the application was not installed"
"${device[@]}" logcat -c
"${device[@]}" shell am start -W -n "$package/.MainActivity" > /dev/null
within 60 shown || fail "the application is not on the screen"
sleep 5
shown || fail "the application left the screen"
log=$("${device[@]}" logcat -d)
if grep -q "PageSizeMismatchDialog for package $package" <<< "$log"; then
  fail "Android warns that the libraries are not made for 16 KiB pages"
fi
if grep -qE "FATAL EXCEPTION|Fatal signal" <<< "$log"; then fail "the application crashed"; fi
echo "OK $(basename "$apk"): starts on Android 16 with memory pages of 16 KiB"
