# Azan

Free prayer-time app for **Windows and Mac**. It sits in the system tray / menu bar, counts down to the next prayer, and plays the azan on time.

- Official **MUIS** timetable for Singapore, calculated times for anywhere else (12 methods, Shafi'i or Hanafi Asr)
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

The bundled timetable comes from data.gov.sg. The **Update MUIS timetable and audio** workflow runs monthly and commits any new data; publish a new release afterwards so users get it. When the table runs out, the app falls back to calculated Singapore times.

## Releasing

1. Bump the version in `package.json`, `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`.
2. Push a tag such as `v0.1.1`. GitHub Actions builds both installers and attaches them to a release.

## Development

Needs Node 22 and Rust. `npm install`, then `npm run tauri dev`. Rust tests: `cd src-tauri && cargo test`.

## Credits

See [CREDITS.md](CREDITS.md). Based on [Sajda](https://github.com/apitlekays/Sajda) by Hafiz Hanif (MIT).
