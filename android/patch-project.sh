#!/usr/bin/env bash
# Adds what the generated Android project needs: the azan as a notification
# sound, permissions, and Android TV launcher support.
set -euo pipefail
app=src-tauri/gen/android/app/src/main
mkdir -p "$app/res/raw"
cp src-tauri/resources/adhan.mp3 "$app/res/raw/adhan.mp3"

python3 - "$app/AndroidManifest.xml" <<'PY'
import sys, re
p = sys.argv[1]
s = open(p).read()
perms = """
    <uses-permission android:name="android.permission.RECORD_AUDIO" />
    <uses-permission android:name="android.permission.MODIFY_AUDIO_SETTINGS" />
    <uses-permission android:name="android.permission.USE_EXACT_ALARM" />
    <uses-permission android:name="android.permission.SCHEDULE_EXACT_ALARM" android:maxSdkVersion="32" />
    <uses-feature android:name="android.software.leanback" android:required="false" />
    <uses-feature android:name="android.hardware.touchscreen" android:required="false" />
    <uses-feature android:name="android.hardware.microphone" android:required="false" />
"""
s = s.replace("<application", perms + "\n    <application", 1)
# Show the app in the Android TV launcher too.
s = s.replace('<category android:name="android.intent.category.LAUNCHER" />',
              '<category android:name="android.intent.category.LAUNCHER" />\n                <category android:name="android.intent.category.LEANBACK_LAUNCHER" />', 1)
open(p, "w").write(s)
print(s)
PY
