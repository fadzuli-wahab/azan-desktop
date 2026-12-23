#!/usr/bin/env bash
# Adds what the generated Android project needs: the azan as a notification
# sound, permissions, Android TV launcher support and home-screen widgets.
set -euo pipefail
app=src-tauri/gen/android/app/src/main
mkdir -p "$app/res/raw"
cp src-tauri/resources/adhan.mp3 "$app/res/raw/adhan.mp3"

# Home-screen widgets (native code and layouts in android/widget/).
pkgdir="$app/java/sg/isgn/azan"
cp android/widget/AzanWidget.kt "$pkgdir/"
cp android/tv/AzanTv.kt "$pkgdir/"
cp -r android/widget/res/. "$app/res/"
cp -r android/tv/res/. "$app/res/"

# Google Play requires new apps to target Android 16 (API 36) from 31 Aug 2026.
gradle=src-tauri/gen/android/app/build.gradle.kts
sed -i -E 's/compileSdk = [0-9]+/compileSdk = 36/; s/targetSdk = [0-9]+/targetSdk = 36/' "$gradle"
grep -nE 'compileSdk|targetSdk|minSdk|versionCode' "$gradle" || true
python3 - "$pkgdir/MainActivity.kt" <<'PY'
import sys
p = sys.argv[1]
s = open(p).read()
hook = """
  // Redraw the home-screen widgets with the latest times when leaving the app.
  override fun onPause() {
    super.onPause()
    AzanWidget.refreshAll(this)
    AzanTv.onPause(this)
  }

  // Android TV: see AzanTv.kt (does nothing on phones).
  override fun onResume() {
    AzanTv.onResume(this)
    super.onResume()
  }

  override fun onWebViewCreate(webView: android.webkit.WebView) {
    super.onWebViewCreate(webView)
    AzanTv.onWebViewCreate(this, webView)
  }
"""
s = s.replace("super.onCreate(savedInstanceState)", "AzanTv.onCreate(this)\n    super.onCreate(savedInstanceState)", 1)
assert "AzanTv.onCreate" in s
i = s.rstrip().rfind("}")
s = s[:i] + hook + s[i:]
open(p, "w").write(s)
print(s)
PY

python3 - "$app/AndroidManifest.xml" <<'PY'
import sys, re
p = sys.argv[1]
s = open(p).read()
perms = """
    <uses-permission android:name="android.permission.RECORD_AUDIO" />
    <uses-permission android:name="android.permission.MODIFY_AUDIO_SETTINGS" />
    <uses-permission android:name="android.permission.SCHEDULE_EXACT_ALARM" />
    <uses-permission android:name="android.permission.FOREGROUND_SERVICE" />
    <uses-permission android:name="android.permission.FOREGROUND_SERVICE_MEDIA_PLAYBACK" />
    <uses-permission android:name="android.permission.SYSTEM_ALERT_WINDOW" />
    <uses-feature android:name="android.software.leanback" android:required="false" />
    <uses-feature android:name="android.hardware.touchscreen" android:required="false" />
    <uses-feature android:name="android.hardware.microphone" android:required="false" />
"""
s = s.replace("<application", perms + "\n    <application", 1)
# Android TV launcher banner (320x180dp), required for TV on Google Play.
s = s.replace("<application", '<application android:banner="@drawable/tv_banner"', 1)
# Show the app in the Android TV launcher too.
s = s.replace('<category android:name="android.intent.category.LAUNCHER" />',
              '<category android:name="android.intent.category.LAUNCHER" />\n                <category android:name="android.intent.category.LEANBACK_LAUNCHER" />', 1)
def receiver(name, info, label, extra=""):
    return f"""
        <receiver android:name=".{name}" android:exported="false" android:label="@string/{label}">
            <intent-filter>
                <action android:name="android.appwidget.action.APPWIDGET_UPDATE" />{extra}
            </intent-filter>
            <meta-data android:name="android.appwidget.provider" android:resource="@xml/{info}" />
        </receiver>"""
system = """
                <action android:name="android.intent.action.TIME_SET" />
                <action android:name="android.intent.action.TIMEZONE_CHANGED" />
                <action android:name="android.intent.action.DATE_CHANGED" />
                <action android:name="android.intent.action.BOOT_COMPLETED" />"""
# Home-screen widget.
widgets = receiver("AzanWidgetLarge", "azan_widget_large", "widget_large_label", system)
# Android TV: azan alarms and playback while another app is on screen.
widgets += """
        <receiver android:name=".AzanTvReceiver" android:exported="false">
            <intent-filter>
                <action android:name="android.intent.action.BOOT_COMPLETED" />
                <action android:name="android.intent.action.MY_PACKAGE_REPLACED" />
                <action android:name="android.intent.action.TIME_SET" />
                <action android:name="android.intent.action.TIMEZONE_CHANGED" />
                <action android:name="android.app.action.SCHEDULE_EXACT_ALARM_PERMISSION_STATE_CHANGED" />
            </intent-filter>
        </receiver>
        <service android:name=".AzanTvService" android:exported="false" android:foregroundServiceType="mediaPlayback" />"""
j = s.rfind("</application>")
s = s[:j] + widgets + "\n    " + s[j:]
open(p, "w").write(s)
print(s)
PY
