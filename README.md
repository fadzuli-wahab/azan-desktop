# Azan

Free prayer-time app for **Windows and Mac**. It sits in the system tray / menu bar, counts down to the next prayer, and plays the azan on time.

- Official **MUIS** timetable for Singapore, refreshed automatically each year
- Anywhere else: detect location from the computer's time zone or pick from ~160 cities; method (JAKIM, KEMENAG, Umm al-Qura, MWL, ISNA, Diyanet and more) and Asar (Shafi'i or Hanafi) are set from the country and can be changed
- Starts with your computer; at prayer time the window pops up on top, the azan plays and a notification shows
- Tray countdown, Stop azan, Mute for today, volume, per-prayer on/off, ± minute adjustments, Hijri date ± days
- Use your own azan MP3
- Five designs to choose from in Settings: Kaca (default), Sejuk, Malam, Zellige, Kampung

## Install

Download from the [latest release](../../releases/latest).

**Windows 10/11**
1. Download `Azan_x.y.z_x64-setup.exe` and run it.
2. If you see "Windows protected your PC", click **More info**, then **Run anyway**.
3. Azan opens and adds itself to start-up. Find it in the tray (click the ^ arrow near the clock if hidden).

**Mac (macOS 10.15 or later, Apple Silicon or Intel)**
1. Download `Azan_x.y.z_universal.dmg`, open it and drag **Azan** into **Applications**.
2. Open Azan. macOS will say it can't be checked: click **Done** (or **OK**).
3. Open **System Settings > Privacy & Security**, scroll down to the message about Azan and click **Open Anyway**, then confirm.
4. Allow notifications when asked. Azan lives in the menu bar (top right).

The warnings appear because the app is not yet code-signed (that costs money; it may come later).

## Updating the MUIS timetable

MUIS publishes a new timetable each year on data.gov.sg (collection 2312) and as a PDF on muis.gov.sg. The PDF often comes first, so the updater reads it when data.gov.sg does not have the year yet. The **Update MUIS timetable and audio** workflow checks on the 1st of every month and commits any new data to `src-tauri/resources/muis.csv`. The app downloads that file from this repo once a day, caches it, and uses it straight away, so **no new release is needed** for a new year. If a year's timetable is not out yet, the app shows estimated times (Singapore 20°/18° calculation, which matched MUIS within 1 minute on every day of 2024 to 2026) and says so on the main screen.

You can also run the workflow by hand: Actions > Update MUIS timetable and audio > Run workflow.

## Releasing

1. Bump the version in `package.json`, `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`.
2. Push a tag such as `v0.1.1`. GitHub Actions builds both installers and attaches them to a release.

## Development

Needs Node 22 and Rust. `npm install`, then `npm run tauri dev`. Rust tests: `cd src-tauri && cargo test`.

## Credits

See [CREDITS.md](CREDITS.md). Based on [Sajda](https://github.com/apitlekays/Sajda) by Hafiz Hanif (MIT).
