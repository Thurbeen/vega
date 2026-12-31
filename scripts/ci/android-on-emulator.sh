#!/usr/bin/env bash
set -euo pipefail

usage="usage: android-on-emulator.sh <system image> <directory for the pictures>"
image="${1:?$usage}"
export VEGA_SHOTS="${2:?$usage}"
root=$(cd "$(dirname "$0")/../.." && pwd)
tools="$ANDROID_HOME/cmdline-tools/latest/bin"
export ADB="$ANDROID_HOME/platform-tools/adb"
mkdir -p "$VEGA_SHOTS"

sudo chmod a+rw /dev/kvm
"$tools/sdkmanager" --install emulator "$image" >/dev/null
echo no | "$tools/avdmanager" create avd --force --name vega --package "$image" --device pixel_5
"$ANDROID_HOME/emulator/emulator" -avd vega -no-window -no-audio -no-boot-anim -no-snapshot \
  -no-metrics -gpu swiftshader_indirect >"$VEGA_SHOTS/emulator.log" 2>&1 &
trap '"$ADB" emu kill >/dev/null 2>&1 || true' EXIT
timeout 300 "$ADB" wait-for-device
timeout 300 "$ADB" shell 'until [ "$(getprop sys.boot_completed)" = 1 ]; do sleep 1; done'
python3 -m unittest discover -s "$root/android/tests" -p test_app.py -v
