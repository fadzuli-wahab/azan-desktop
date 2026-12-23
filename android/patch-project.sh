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
  }

  // Android 12+: "Alarms & reminders" lets the azan notification fire exactly on
  // time. It is off by default on Android 14+, so ask once each time the app opens
  // until it is allowed. The app reschedules when it comes back to the front.
  private var askedExactAlarm = false
  override fun onResume() {
    super.onResume()
    if (android.os.Build.VERSION.SDK_INT < 31 || askedExactAlarm) return
    val am = getSystemService(android.app.AlarmManager::class.java) ?: return
    if (am.canScheduleExactAlarms()) return
    val intent = android.content.Intent(
      android.provider.Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM,
      android.net.Uri.parse("package:" + packageName))
    if (intent.resolveActivity(packageManager) == null) return
    askedExactAlarm = true
    android.os.Handler(android.os.Looper.getMainLooper()).postDelayed({
      if (isFinishing || am.canScheduleExactAlarms()) return@postDelayed
      android.app.AlertDialog.Builder(this)
        .setTitle("Play the azan on time")
        .setMessage("Please allow Azan to set alarms and reminders. Then the azan plays exactly at each prayer time, even when the app is closed.")
        .setPositiveButton("Allow") { _, _ ->
          try { startActivity(intent) } catch (e: Exception) {}
        }
        .setNegativeButton("Not now", null)
        .show()
    }, 3000)
  }
"""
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
j = s.rfind("</application>")
s = s[:j] + widgets + "\n    " + s[j:]
open(p, "w").write(s)
print(s)
PY
