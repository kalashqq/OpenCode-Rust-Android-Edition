#!/usr/bin/env bash
# Run against a booted Android device with ARM64 support. Uses a fresh Debug install in CI.
set -euo pipefail
apk=${1:-src-tauri/gen/android/app/build/outputs/apk/debug/app-debug.apk}
package=dev.opencode.mobile
adb wait-for-device
adb shell getprop ro.product.cpu.abilist | grep -q arm64-v8a
adb install -r "$apk"
adb shell am start -W -S -n "$package/.StartActivity"
# The database is created only after the bundled UI calls the Rust IPC handler.
for attempt in $(seq 1 60); do
  if adb shell run-as "$package" find . -name history.db | grep -q 'history.db' &&
      ! adb shell run-as "$package" cat shared_prefs/startup.xml | grep -q 'name="stage"'; then
    adb shell pidof "$package"
    echo "WebView, native commands and SQLite started"
    exit 0
  fi
  sleep 2
done
echo "No database after launch" >&2
exit 1
