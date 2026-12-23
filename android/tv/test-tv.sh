#!/usr/bin/env bash
# Android TV emulator check: remote control, then the azan with the app closed.
# Saves screenshots and the log to android/debug/tv/.
set -x
apk="$1"
out=android/debug/tv
rm -rf "$out"; mkdir -p "$out"
pkg=sg.isgn.azan
shot() { adb exec-out screencap -p > "$out/$1.png"; }
key() { for k in "$@"; do adb shell input keyevent "$k"; sleep 1; done; }
# Sets the TV's clock to 20 seconds before the next alarm the app has set.
to_next_azan() {
  local at
  at=$(adb shell cat /data/data/$pkg/widget.json | python3 -c '
import json,sys,time
now=float(sys.argv[1])
print(min(p["ts"] for d in json.load(sys.stdin)["days"] for p in d["prayers"] if p["azan"] and p["ts"]>now+30)-20)' "$(adb shell date +%s | tr -d '\r')")
  adb shell date "@$at"
}
adb wait-for-device
adb root; sleep 5; adb wait-for-device
adb shell settings put global auto_time 0
adb shell setprop persist.sys.timezone Asia/Singapore
adb install -r "$apk"
adb logcat -c
adb shell am start -a android.intent.action.MAIN -c android.intent.category.LEANBACK_LAUNCHER -n $pkg/.MainActivity
sleep 30; shot 1-start
key DPAD_CENTER; sleep 1; shot 2-today
key DPAD_CENTER; sleep 2; shot 3-settings
key DPAD_CENTER; shot 4-design-list
key BACK BACK; shot 5-back-to-today
# 1. No permissions: what the app says about the next alarm.
key HOME; sleep 3; shot 6-home
adb shell dumpsys alarm | grep -A4 "$pkg" | head -40 > "$out/alarms.txt"
# 2. Exact alarms only: a service plays the azan.
adb shell appops set $pkg SCHEDULE_EXACT_ALARM allow; sleep 2
to_next_azan; sleep 30; shot 7-service-playing
adb shell dumpsys activity services $pkg | grep -E "ServiceRecord|isForeground|types" > "$out/service.txt"
adb shell dumpsys media_session | grep -A6 "$pkg" | head -20 >> "$out/service.txt"
key MEDIA_STOP; sleep 2
adb shell dumpsys activity services $pkg | grep -c ServiceRecord >> "$out/service.txt"
# 3. Over other apps too: the app opens with the words, from a cold start.
adb shell appops set $pkg SYSTEM_ALERT_WINDOW allow
adb shell am kill $pkg; sleep 2
adb shell pidof $pkg > "$out/killed.txt" || echo "process gone" > "$out/killed.txt"
to_next_azan; sleep 50; shot 8-opened-by-azan
key DPAD_CENTER; sleep 2; shot 9-stopped
adb logcat -d > /tmp/tv-log.txt
grep -E "AzanTv|AndroidRuntime|FATAL|RustStdoutStderr|chromium.*(ERROR|Uncaught)|Tauri/Console| F DEBUG" /tmp/tv-log.txt | tail -300 > "$out/logcat.txt"
adb shell cat /data/data/$pkg/azan.log > "$out/azan.log"
ls -la "$out"
