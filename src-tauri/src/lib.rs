//! Azan desktop app. Tray/menu bar app that shows prayer times and plays
//! the azan. Tray, scheduler and audio approach adapted from Sajda
//! (https://github.com/apitlekays/Sajda, MIT, (c) Hafiz Hanif).
mod audio;
#[cfg(mobile)]
mod mobile;
mod muis;
mod settings;
mod store;
mod timing;
mod times;

use audio::Audio;
use chrono::{Local, TimeZone, Utc};
use serde::Serialize;
use settings::Settings;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
#[cfg(desktop)]
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
#[cfg(desktop)]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
#[cfg(desktop)]
use tauri::{WindowEvent, Wry};
use tauri::{AppHandle, Emitter, Manager};
#[cfg(desktop)]
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_notification::NotificationExt;

pub struct AppState {
    settings: Mutex<Settings>,
    triggered: Mutex<HashSet<(String, i64)>>,
    last_alert: Mutex<Option<Alert>>,
    #[cfg(desktop)]
    mute_item: Mutex<Option<CheckMenuItem<Wry>>>,
    #[cfg(desktop)]
    next_item: Mutex<Option<MenuItem<Wry>>>,
}

#[derive(Serialize, Clone)]
struct Overview {
    today: times::DaySchedule,
    next: Option<times::PrayerTime>,
    now: i64,
    playing: bool,
    muted_today: bool,
    muis_until: Option<String>,
}

#[derive(Serialize, Clone)]
struct Alert {
    key: String,
    name: String,
    ts: i64,
}

fn current_settings(app: &AppHandle) -> Settings {
    app.state::<AppState>().settings.lock().unwrap().clone()
}

fn fmt_time(ts: i64, use_24h: bool) -> String {
    let dt = Local.timestamp_opt(ts, 0).single().unwrap_or_else(Local::now);
    if use_24h {
        dt.format("%H:%M").to_string()
    } else {
        dt.format("%-I:%M %p").to_string()
    }
}

/// The user's imported azan for this prayer, if any. None means the bundled azan.
/// Subuh uses its own recording when there is one, otherwise the general one.
fn azan_path(app: &AppHandle, s: &Settings, key: &str) -> Option<PathBuf> {
    let existing = |n: &Option<String>| {
        n.as_ref()
            .map(|name| settings::data_dir(app).join(name))
            .filter(|p| p.exists())
    };
    if key == "fajr" {
        if let Some(p) = existing(&s.custom_audio_fajr) {
            return Some(p);
        }
    }
    existing(&s.custom_audio)
}

/// The recording to play: a custom file only if it is long enough to be a full azan,
/// otherwise the bundled azan (a short clip, like a ringtone cut, used to end the azan early).
fn playable_path(app: &AppHandle, s: &Settings, key: &str) -> Option<PathBuf> {
    let p = azan_path(app, s, key)?;
    match audio::length_secs(&p) {
        Some(len) if len < audio::MIN_AZAN_SECS => {
            log_line(app, &format!("{} is only {len:.0}s; playing the bundled azan", p.display()));
            None
        }
        _ => Some(p),
    }
}

/// Appends a line to azan.log in the app data folder, for troubleshooting.
fn log_line(app: &AppHandle, msg: &str) {
    use std::io::Write;
    let path = settings::data_dir(app).join("azan.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{} {msg}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
    }
}

// ---------- window helpers ----------

pub fn show_main(app: &AppHandle) {
    #[cfg(desktop)]
    if let Some(w) = app.get_webview_window("main") {
        #[cfg(target_os = "macos")]
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    };
}

fn hide_main(app: &AppHandle) {
    #[cfg(desktop)]
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_always_on_top(false);
        let _ = w.hide();
        #[cfg(target_os = "macos")]
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    };
}

fn pop_up(app: &AppHandle) {
    #[cfg(desktop)]
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_always_on_top(true);
        let _ = w.center();
    };
    show_main(app);
}

fn release_on_top(app: &AppHandle) {
    #[cfg(desktop)]
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_always_on_top(false);
    };
}

// ---------- commands ----------

#[tauri::command]
fn get_settings(app: AppHandle) -> Settings {
    current_settings(&app)
}

#[tauri::command]
fn save_settings(app: AppHandle, settings: Settings) -> Result<Settings, String> {
    settings::save(&app, &settings)?;
    app.state::<Audio>().set_volume(settings.volume);
    *app.state::<AppState>().settings.lock().unwrap() = settings.clone();
    sync_mute_item(&app, &settings);
    #[cfg(mobile)]
    mobile::schedule(&app, &settings);
    let _ = app.emit("settings-changed", &settings);
    Ok(settings)
}

#[tauri::command]
fn get_overview(app: AppHandle) -> Overview {
    let s = current_settings(&app);
    let now = Utc::now().timestamp();
    Overview {
        today: times::schedule_for(&s, times::today(&s)),
        next: times::next_prayer(&s, now),
        now,
        playing: app.state::<Audio>().is_playing(),
        muted_today: s.muted_today(),
        muis_until: muis::last_date().map(|d| d.format("%Y-%m-%d").to_string()),
    }
}

#[tauri::command]
fn get_schedule_for(app: AppHandle, date: String) -> Result<times::DaySchedule, String> {
    let d = chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d").map_err(|e| e.to_string())?;
    Ok(times::schedule_for(&current_settings(&app), d))
}

/// The prayer whose azan is playing now, for a page that loads after it started.
#[tauri::command]
fn get_alert(app: AppHandle) -> Option<Alert> {
    let now = Utc::now().timestamp();
    let playing = app.state::<Audio>().is_playing();
    let state = app.state::<AppState>();
    let last = state.last_alert.lock().unwrap().clone();
    last.filter(|a| now - a.ts < if playing { 15 * 60 } else { 10 })
}

#[tauri::command]
fn stop_azan(app: AppHandle) {
    app.state::<Audio>().stop("Stop pressed");
    release_on_top(&app);
}

#[tauri::command]
fn dismiss_alert(app: AppHandle) {
    release_on_top(&app);
}

#[tauri::command]
async fn test_azan(app: AppHandle, slot: Option<String>) -> Result<(), String> {
    let s = current_settings(&app);
    let key = slot.unwrap_or_else(|| "dhuhr".into());
    let res = app.state::<Audio>().play(playable_path(&app, &s, &key), s.volume);
    if let Err(e) = &res {
        log_line(&app, &format!("test azan failed: {e}"));
    }
    res.map_err(|e| format!("The azan could not play: {e}"))
}

#[derive(Serialize)]
struct Timing {
    /// Start of each line in seconds
    starts: Vec<f64>,
    /// The recording includes "As-salatu khairum minan naum"
    subuh: bool,
    /// Timings were tapped by the user rather than detected
    manual: bool,
}

/// File name of the recording in a slot, if the user has one.
fn slot_file(s: &Settings, slot: &str) -> Option<String> {
    if slot == "fajr" {
        s.custom_audio_fajr.clone()
    } else {
        s.custom_audio.clone()
    }
}

/// Finds the lines in the recording in a slot straight after it is chosen,
/// so the user sees whether the words will follow it.
#[tauri::command]
async fn analyse_azan(app: AppHandle, slot: String) -> Result<timing::Analysis, String> {
    let s = current_settings(&app);
    let name = slot_file(&s, &slot).ok_or("No recording chosen")?;
    let path = settings::data_dir(&app).join(name);
    let lines = if slot == "fajr" { timing::LINES_SUBUH } else { timing::LINES };
    tauri::async_runtime::spawn_blocking(move || timing::analyse(&path, lines))
        .await
        .map_err(|e| e.to_string())
}

/// Custom recordings too short to be a full azan (the bundled azan plays instead):
/// slot ("all" / "fajr") and length in seconds.
#[tauri::command]
async fn short_recordings(app: AppHandle) -> Vec<(String, f64)> {
    let s = current_settings(&app);
    let dir = settings::data_dir(&app);
    tauri::async_runtime::spawn_blocking(move || {
        [("all", &s.custom_audio), ("fajr", &s.custom_audio_fajr)]
            .into_iter()
            .filter_map(|(slot, f)| {
                let len = audio::length_secs(&dir.join(f.as_ref()?))?;
                (len < audio::MIN_AZAN_SECS).then(|| (slot.to_string(), len))
            })
            .collect()
    })
    .await
    .unwrap_or_default()
}

/// Saves line start times tapped by the user for the recording in a slot.
#[tauri::command]
fn save_line_timing(app: AppHandle, slot: String, starts: Vec<f64>) -> Result<Settings, String> {
    let mut s = current_settings(&app);
    let name = slot_file(&s, &slot).ok_or("Choose your own recording first")?;
    let n = if slot == "fajr" { timing::LINES_SUBUH } else { timing::LINES };
    if starts.len() != n || starts.windows(2).any(|w| w[1] <= w[0]) {
        return Err(format!("Tap once at the start of each of the {n} lines"));
    }
    s.line_timings.insert(name, starts);
    save_settings(app, s)
}

/// Goes back to automatic timing for the recording in a slot.
#[tauri::command]
fn clear_line_timing(app: AppHandle, slot: String) -> Result<Settings, String> {
    let mut s = current_settings(&app);
    if let Some(name) = slot_file(&s, &slot) {
        s.line_timings.remove(&name);
    }
    save_settings(app, s)
}

/// When each line of the azan for this prayer starts, for highlighting the words.
#[tauri::command]
async fn azan_timing(app: AppHandle, key: String) -> Timing {
    let s = current_settings(&app);
    let (app2, s2, key2) = (app.clone(), s.clone(), key.clone());
    let path = tauri::async_runtime::spawn_blocking(move || playable_path(&app2, &s2, &key2))
        .await
        .unwrap_or(None);
    let subuh = key == "fajr"
        && s.custom_audio_fajr.is_some()
        && path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned())
            == s.custom_audio_fajr;
    let lines = if subuh { timing::LINES_SUBUH } else { timing::LINES };
    let file = path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
    if let Some(t) = file.and_then(|f| s.line_timings.get(&f)).filter(|t| t.len() == lines) {
        return Timing { starts: t.clone(), subuh, manual: true };
    }
    let starts = tauri::async_runtime::spawn_blocking(move || {
        timing::starts(path.as_deref(), audio::BUNDLED, lines)
    })
    .await
    .unwrap_or_default();
    Timing { starts, subuh, manual: false }
}

#[tauri::command]
fn import_audio(app: AppHandle, path: String, slot: Option<String>) -> Result<Settings, String> {
    let fajr = slot.as_deref() == Some("fajr");
    let src = PathBuf::from(&path);
    audio::validate(&src)?;
    if let Some(len) = audio::length_secs(&src).filter(|l| *l < audio::MIN_AZAN_SECS) {
        return Err(format!(
            "This recording is only {}:{:02} long. A full azan is usually 2 to 5 minutes, so this may be a ringtone or a short cut. Please choose the full recording.",
            len as u64 / 60,
            len as u64 % 60
        ));
    }
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp3")
        .to_lowercase();
    let name = format!("{}.{ext}", if fajr { "custom_adhan_subuh" } else { "custom_adhan" });
    std::fs::copy(&src, settings::data_dir(&app).join(&name)).map_err(|e| e.to_string())?;
    set_custom_audio(app, fajr, name)
}

/// Points a slot (Subuh, or all prayers) at a file in the app data folder.
fn set_custom_audio(app: AppHandle, fajr: bool, name: String) -> Result<Settings, String> {
    timing::clear();
    let dir = settings::data_dir(&app);
    let mut s = current_settings(&app);
    s.line_timings.remove(&name);
    let target = if fajr { &mut s.custom_audio_fajr } else { &mut s.custom_audio };
    if let Some(old) = target.replace(name.clone()) {
        if old != name {
            let _ = std::fs::remove_file(dir.join(old));
        }
    }
    save_settings(app, s)
}

/// Saves an azan recorded in the Azan Trainer (WAV bytes; header "slot": fajr or all).
#[tauri::command]
fn save_recorded_azan(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<Settings, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("No recording was received".into());
    };
    let fajr = request.headers().get("slot").and_then(|v| v.to_str().ok()) == Some("fajr");
    let name = if fajr { "recorded_azan_subuh.wav" } else { "recorded_azan.wav" }.to_string();
    let path = settings::data_dir(&app).join(&name);
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    audio::validate(&path)?;
    set_custom_audio(app, fajr, name)
}

/// Imports an azan file the page read itself (phones hand out content links,
/// not file paths). Headers: "slot" (fajr or all) and "ext" (mp3, m4a, wav).
#[tauri::command]
fn import_audio_bytes(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<Settings, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("No file was received".into());
    };
    let header = |k: &str| request.headers().get(k).and_then(|v| v.to_str().ok()).map(str::to_string);
    let fajr = header("slot").as_deref() == Some("fajr");
    let ext = match header("ext").unwrap_or_default().to_lowercase().as_str() {
        e @ ("mp3" | "m4a" | "wav" | "aac") => e.to_string(),
        _ => "mp3".to_string(),
    };
    let name = format!("{}.{ext}", if fajr { "custom_adhan_subuh" } else { "custom_adhan" });
    let tmp = settings::data_dir(&app).join(format!("import.{ext}"));
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    if let Err(e) = audio::validate(&tmp) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, settings::data_dir(&app).join(&name)).map_err(|e| e.to_string())?;
    set_custom_audio(app, fajr, name)
}

/// Line timings of the built-in (teacher) azan, for the Azan Trainer.
#[tauri::command]
async fn teacher_timing() -> Vec<f64> {
    tauri::async_runtime::spawn_blocking(|| timing::starts(None, audio::BUNDLED, timing::LINES))
        .await
        .unwrap_or_default()
}

#[tauri::command]
fn reset_audio(app: AppHandle, slot: Option<String>) -> Result<Settings, String> {
    let mut s = current_settings(&app);
    let target = if slot.as_deref() == Some("fajr") { &mut s.custom_audio_fajr } else { &mut s.custom_audio };
    if let Some(name) = target.take() {
        let _ = std::fs::remove_file(settings::data_dir(&app).join(&name));
        s.line_timings.remove(&name);
    }
    save_settings(app, s)
}

#[tauri::command]
fn toggle_mute_today(app: AppHandle) -> Result<bool, String> {
    let mut s = current_settings(&app);
    if s.muted_today() {
        s.muted_date = None;
    } else {
        s.muted_date = Some(Local::now().format("%Y-%m-%d").to_string());
        app.state::<Audio>().stop("muted for today");
    }
    let muted = s.muted_today();
    save_settings(app, s)?;
    Ok(muted)
}

/// Makes the window large (sized to the screen) while the startup dua or the
/// azan pop-up shows, then puts it back to the normal size.
#[tauri::command]
fn big_window(app: AppHandle, big: bool) {
    #[cfg(mobile)]
    let _ = (app, big);
    #[cfg(desktop)]
    {
    let Some(w) = app.get_webview_window("main") else { return };
    let (width, height) = if big {
        match w.current_monitor() {
            Ok(Some(m)) => {
                let s = m.size().to_logical::<f64>(m.scale_factor());
                ((s.width * 0.5).clamp(400.0, 900.0), (s.height * 0.8).clamp(680.0, 900.0))
            }
            _ => (640.0, 760.0),
        }
    } else {
        (400.0, 680.0)
    };
    let _ = w.set_size(tauri::LogicalSize::new(width, height));
    let _ = w.center();
    };
}

#[tauri::command]
async fn get_autostart(app: AppHandle) -> bool {
    autostart_enabled(&app)
}

#[cfg(desktop)]
fn autostart_enabled(app: &AppHandle) -> bool {
    if store::is_packaged() {
        store::startup_enabled()
    } else {
        app.autolaunch().is_enabled().unwrap_or(false)
    }
}

#[cfg(mobile)]
fn autostart_enabled(_app: &AppHandle) -> bool {
    false
}

#[tauri::command]
async fn set_autostart(app: AppHandle, on: bool) -> Result<bool, String> {
    set_autostart_inner(&app, on)
}

#[cfg(desktop)]
fn set_autostart_inner(app: &AppHandle, on: bool) -> Result<bool, String> {
    if store::is_packaged() {
        store::set_startup(on)
    } else {
        let l = app.autolaunch();
        if on { l.enable() } else { l.disable() }.map_err(|e| e.to_string())?;
        Ok(l.is_enabled().unwrap_or(on))
    }
}

#[cfg(mobile)]
fn set_autostart_inner(_app: &AppHandle, _on: bool) -> Result<bool, String> {
    Err("Not available on phones".into())
}

#[tauri::command]
fn hide_window(app: AppHandle) {
    hide_main(&app);
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

// ---------- tray ----------

fn sync_mute_item(app: &AppHandle, s: &Settings) {
    #[cfg(mobile)]
    let _ = (app, s);
    #[cfg(desktop)]
    if let Some(item) = app.state::<AppState>().mute_item.lock().unwrap().as_ref() {
        let _ = item.set_checked(s.muted_today());
    };
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[cfg(desktop)]
/// Monospace digits keep the menu bar text from jumping (idea from Sajda).
fn mono_digits(input: &str) -> String {
    input
        .chars()
        .map(|c| match c.to_digit(10) {
            Some(d) => char::from_u32(0x1D7F6 + d).unwrap_or(c),
            None => c,
        })
        .collect()
}

#[cfg_attr(mobile, allow(dead_code))]
fn countdown(secs: i64) -> String {
    let secs = secs.max(0);
    format!("{}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
}

#[cfg(desktop)]
fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let next = MenuItem::with_id(app, "next", "Loading…", false, None::<&str>)?;
    let open = MenuItem::with_id(app, "open", "Open Azan", true, None::<&str>)?;
    let stop = MenuItem::with_id(app, "stop", "Stop azan", true, None::<&str>)?;
    let s = current_settings(app);
    let mute = CheckMenuItem::with_id(app, "mute", "Mute azan for today", true, s.muted_today(), None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Azan", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &next,
            &PredefinedMenuItem::separator(app)?,
            &open,
            &stop,
            &mute,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    #[cfg(target_os = "macos")]
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray-template.png"))?;
    #[cfg(not(target_os = "macos"))]
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))?;

    let builder = TrayIconBuilder::with_id("main")
        .icon(icon)
        .tooltip("Azan")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main(app),
            "stop" => {
                app.state::<Audio>().stop("Stop azan in the tray menu");
                release_on_top(app);
            }
            "mute" => {
                let _ = toggle_mute_today(app.clone());
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                // Only opens the window. It used to stop a playing azan too,
                // which cut the azan short when someone clicked the icon to look.
                show_main(tray.app_handle());
            }
        });

    #[cfg(target_os = "macos")]
    let builder = builder.icon_as_template(true);

    builder.build(app)?;
    let state = app.state::<AppState>();
    *state.mute_item.lock().unwrap() = Some(mute);
    *state.next_item.lock().unwrap() = Some(next);
    Ok(())
}

// ---------- scheduler ----------

fn fire(app: &AppHandle, s: &Settings, p: &times::PrayerTime) {
    let at = fmt_time(p.ts, s.use_24h);
    if p.key == "sunrise" {
        if cfg!(desktop) && s.notifications && s.azan_on("sunrise") {
            let _ = app
                .notification()
                .builder()
                .title(format!("{} {}", p.name, at))
                .body("Sunrise. The time for Subuh has ended.")
                .show();
        }
        return;
    }

    // On phones the notification is scheduled ahead (see mobile.rs).
    if cfg!(desktop) && s.notifications {
        let _ = app
            .notification()
            .builder()
            .title(format!("{} {}", p.name, at))
            .body(format!("It is time for {} prayer.", p.name))
            .show();
    }

    // Phones: the scheduled notification was taken back (the app plays the azan).
    #[cfg(mobile)]
    if p.key != "sunrise" && (s.notifications || s.azan_on(&p.key)) {
        mobile::show_now(app, format!("{} {}", p.name, at), format!("It is time for {} prayer.", p.name));
    }

    if s.azan_on(&p.key) && !s.muted_today() {
        let app2 = app.clone();
        let (s2, key) = (s.clone(), p.key.clone());
        let (vol, name) = (s.volume, p.name.clone());
        // Off the scheduler task: play() waits for the audio thread to confirm.
        std::thread::spawn(move || {
            let path = playable_path(&app2, &s2, &key);
            match app2.state::<Audio>().play(path, vol) {
                Ok(()) => log_line(&app2, &format!("{name}: azan started")),
                Err(e) => {
                    log_line(&app2, &format!("{name}: azan failed: {e}"));
                    // Phones: fall back to the notification with the azan sound.
                    #[cfg(mobile)]
                    mobile::azan_now(&app2, name.clone());
                }
            }
        });
    }

    if s.popup {
        pop_up(app);
    }
    let alert = Alert {
        key: p.key.clone(),
        name: p.name.clone(),
        ts: p.ts,
    };
    *app.state::<AppState>().last_alert.lock().unwrap() = Some(alert.clone());
    let _ = app.emit("prayer-alert", alert);
}

fn start_scheduler(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        let mut last_day = String::new();
        loop {
            tick.tick().await;
            let s = current_settings(&app);
            let now = Utc::now().timestamp();
            let window = times::upcoming_window(&s);

            // Phones: the app is open, so it plays the azan itself (with the
            // highlighted words). Take back the scheduled notification sound.
            #[cfg(mobile)]
            for p in window.iter().filter(|p| p.key != "sunrise" && p.ts > now && p.ts - now <= 3) {
                mobile::cancel(&app, p);
            }

            // TV: while another app is on screen the native side plays the azan
            // or opens this app (android/tv/AzanTv.kt), so wait to be on screen.
            #[cfg(mobile)]
            if mobile::tv_in_background(&app) {
                if app.state::<Audio>().is_playing() {
                    app.state::<Audio>().stop("left the app on a TV");
                }
                continue;
            }

            // Fire anything that started within the last minute.
            for p in window.iter().filter(|p| p.ts <= now && now - p.ts < 60) {
                let key = (p.key.clone(), p.ts);
                let state = app.state::<AppState>();
                let first = state.triggered.lock().unwrap().insert(key);
                if first {
                    fire(&app, &s, p);
                }
            }
            app.state::<AppState>()
                .triggered
                .lock()
                .unwrap()
                .retain(|(_, ts)| now - ts < 2 * 86400);

            // New day: refresh mute tick and the UI.
            let day = Local::now().format("%Y-%m-%d").to_string();
            if day != last_day {
                last_day = day;
                sync_mute_item(&app, &s);
                #[cfg(mobile)]
                mobile::schedule(&app, &s);
                let _ = app.emit("day-changed", ());
            }

            // Tray text.
            #[cfg(desktop)]
            if let Some(next) = window.iter().find(|p| p.ts > now) {
                let left = countdown(next.ts - now);
                let at = fmt_time(next.ts, s.use_24h);
                if let Some(tray) = app.tray_by_id("main") {
                    #[cfg(target_os = "macos")]
                    let _ = tray.set_title(Some(mono_digits(&format!(" {} -{}", next.name, left))));
                    let _ = tray.set_tooltip(Some(format!("Azan: {} at {} (in {})", next.name, at, left)));
                }
                if let Some(item) = app.state::<AppState>().next_item.lock().unwrap().as_ref() {
                    let _ = item.set_text(format!("Next: {} at {}", next.name, at));
                }
            }

            let audio = app.state::<Audio>();
            let _ = app.emit("tick", (now, audio.is_playing(), audio.elapsed()));
        }
    });
}

/// Keeps the MUIS timetable current. Checks a few seconds after start, then
/// daily, or every 6 hours when the table runs out within 60 days.
fn start_muis_refresh(app: AppHandle, cache: PathBuf) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(10));
        loop {
            let before = muis::last_date();
            match muis::refresh(&cache) {
                Ok(n) => {
                    println!("MUIS timetable refreshed: {n} days");
                    if muis::last_date() != before {
                        let _ = app.emit("day-changed", ());
                    }
                }
                Err(e) => eprintln!("MUIS refresh failed: {e}"),
            }
            let soon = chrono::Local::now().date_naive() + chrono::Duration::days(60);
            let short = muis::last_date().map(|d| d < soon).unwrap_or(true);
            std::thread::sleep(Duration::from_secs(if short { 6 * 3600 } else { 24 * 3600 }));
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ));
    builder
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let mut s = settings::load(&handle);

            // Start at login is on by default (first run only, user can turn it off).
            if !s.first_run_done {
                // A Store (MSIX) install uses its StartupTask, enabled in the manifest.
                #[cfg(desktop)]
                if !store::is_packaged() {
                    let _ = handle.autolaunch().enable();
                }
                s.first_run_done = true;
                let _ = settings::save(&handle, &s);
            }

            // MUIS timetable: cached download first, then refresh in the background.
            let cache = settings::data_dir(&handle).join("muis-cache.csv");
            muis::load_cache(&cache);
            start_muis_refresh(handle.clone(), cache);

            let log_app = handle.clone();
            app.manage(Audio::start(Box::new(move |m: &str| log_line(&log_app, m))));
            // Work out the word timings for the bundled azan ahead of time.
            std::thread::spawn(|| {
                timing::starts(None, audio::BUNDLED, timing::LINES);
            });
            app.manage(AppState {
                settings: Mutex::new(s),
                triggered: Mutex::new(HashSet::new()),
                last_alert: Mutex::new(None),
                #[cfg(desktop)]
                mute_item: Mutex::new(None),
                #[cfg(desktop)]
                next_item: Mutex::new(None),
            });

            #[cfg(desktop)]
            build_tray(&handle)?;
            #[cfg(mobile)]
            mobile::setup(&handle);
            start_scheduler(handle.clone());

            let from_login =
                std::env::args().any(|a| a == "--autostart") || store::launched_at_login();
            // At login the app stays in the tray, unless the startup dua is on.
            let show_dua = app.state::<AppState>().settings.lock().unwrap().dua_on_start;
            if from_login && !show_dua {
                #[cfg(target_os = "macos")]
                let _ = handle.set_activation_policy(tauri::ActivationPolicy::Accessory);
            } else {
                show_main(&handle);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window keeps the app running in the tray.
            #[cfg(desktop)]
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                hide_main(window.app_handle());
            };
            let _ = (window, event);
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            get_overview,
            get_schedule_for,
            get_alert,
            stop_azan,
            dismiss_alert,
            test_azan,
            import_audio,
            azan_timing,
            save_line_timing,
            analyse_azan,
            short_recordings,
            clear_line_timing,
            save_recorded_azan,
            import_audio_bytes,
            teacher_timing,
            reset_audio,
            toggle_mute_today,
            hide_window,
            get_autostart,
            big_window,
            set_autostart,
            quit_app
        ])
        .build(tauri::generate_context!())
        .expect("error while building the app")
        .run(|app, event| {
            // macOS: clicking the app in the Dock, Launchpad or Finder while it runs
            // in the menu bar (e.g. after starting at login) should show the window.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                show_main(app);
            }
            let _ = (app, event);
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countdown_format() {
        assert_eq!(countdown(3725), "1:02:05");
        assert_eq!(countdown(-5), "0:00:00");
    }

    #[test]
    fn mono() {
        assert_eq!(mono_digits("a1").chars().nth(1), Some('\u{1D7F7}'));
    }
}
