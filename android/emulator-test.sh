#!/usr/bin/env bash
# Installs the APK on the emulator, opens the app, and saves the log and a
# screenshot to android/debug/ for troubleshooting.
set -x
apk="$1"
mkdir -p android/debug
adb wait-for-device
adb shell getprop ro.build.version.release
adb install -r "$apk"
adb logcat -c
adb shell am start -n sg.isgn.azan/.MainActivity
sleep 30
adb shell pidof sg.isgn.azan > android/debug/pid.txt || echo "NOT RUNNING" > android/debug/pid.txt
adb exec-out screencap -p > android/debug/screen.png
# Leave the app (redraws the widgets), then check it didn't crash.
adb shell input keyevent KEYCODE_HOME
sleep 5
adb shell pidof sg.isgn.azan >> android/debug/pid.txt || echo "NOT RUNNING after home" >> android/debug/pid.txt
adb shell dumpsys package sg.isgn.azan | grep -iE "AzanWidget" | head > android/debug/widgets.txt || true
adb logcat -d > android/debug/logcat-full.txt
grep -iE "azan|tauri|rust|panic|fatal|AndroidRuntime|chromium|wry|webview|DEBUG" android/debug/logcat-full.txt | tail -800 > android/debug/logcat.txt
ls -la android/debug
