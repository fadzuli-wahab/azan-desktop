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
# Sets the TV's clock to 20 seconds before the next alarm the app has set
# (TV images don't allow root, so the time comes from the app's log).
to_next_azan() {
  local at
  at=$(adb logcat -d -s AzanTv | grep -o 'at=[0-9]*' | tail -1 | cut -d= -f2)
  adb shell cmd alarm set-time $((at - 20000))
  { echo "alarm at $at"; adb shell date; } >> "$out/clock.txt"
}
adb wait-for-device
adb shell settings put global auto_time 0
adb shell cmd alarm set-timezone Asia/Singapore
adb install -r "$apk"
adb logcat -c
adb shell am start -a android.intent.action.MAIN -c android.intent.category.LEANBACK_LAUNCHER -n $pkg/.MainActivity
sleep 10; shot 0-first-10s
sleep 20; shot 1-start
adb shell dumpsys activity exit-info $pkg > "$out/exit-info.txt"
# If the first start was interrupted, open it again so the rest can be checked.
adb shell am start -a android.intent.action.MAIN -c android.intent.category.LEANBACK_LAUNCHER -n $pkg/.MainActivity
sleep 8; shot 2-today
key DPAD_CENTER; sleep 1; shot 2b-dua-closed
key DPAD_CENTER; sleep 2; shot 3-settings
key DPAD_CENTER; sleep 1; shot 4-design-list
key BACK
for i in $(seq 15); do adb shell input keyevent DPAD_DOWN; done; sleep 1; shot 4b-play-when-closed
key DPAD_CENTER; sleep 3; shot 4c-exact-alarm-page
key BACK; sleep 1; key DPAD_DOWN DPAD_CENTER; sleep 3; shot 4d-overlay-page
key BACK; sleep 1; key BACK; shot 5-back-to-today
# 1. No permissions: what the app says about the next alarm.
key HOME; sleep 3; shot 6-home
adb shell dumpsys alarm | grep -A4 "$pkg" | head -40 > "$out/alarms.txt"
# 2. Exact alarms only: a service plays the azan.
adb shell appops set $pkg SCHEDULE_EXACT_ALARM allow; sleep 2
to_next_azan; sleep 21; shot 7-service-playing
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
grep -E "AzanTv|ActivityManager: .*(sg.isgn|Killing)|ActivityTaskManager: .*(START|sg.isgn)|AndroidRuntime|FATAL|RustStdoutStderr|chromium.*(ERROR|Uncaught)|Tauri/Console| F DEBUG" /tmp/tv-log.txt | grep -v s_glBind | tail -400 > "$out/logcat.txt"
ls -la "$out"
adb shell dumpsys activity exit-info $pkg >> "$out/exit-info.txt"
