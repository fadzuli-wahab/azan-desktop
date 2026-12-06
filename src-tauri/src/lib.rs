//! Azan desktop app. Tray/menu bar app that shows prayer times and plays
//! the azan. Tray, scheduler and audio approach adapted from Sajda
//! (https://github.com/apitlekays/Sajda, MIT, (c) Hafiz Hanif).
mod audio;
mod muis;
mod settings;
mod store;
mod times;

use audio::Audio;
use chrono::{Local, TimeZone, Utc};
use serde::Serialize;
use settings::Settings;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent, Wry};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_notification::NotificationExt;

pub struct AppState {
    settings: Mutex<Settings>,
    triggered: Mutex<HashSet<(String, i64)>>,
    mute_item: Mutex<Option<CheckMenuItem<Wry>>>,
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

/// The user's imported azan, if any. None means the bundled azan.
fn azan_path(app: &AppHandle, s: &Settings) -> Option<PathBuf> {
    s.custom_audio
        .as_ref()
        .map(|name| settings::data_dir(app).join(name))
        .filter(|p| p.exists())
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
    if let Some(w) = app.get_webview_window("main") {
        #[cfg(target_os = "macos")]
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn hide_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_always_on_top(false);
        let _ = w.hide();
        #[cfg(target_os = "macos")]
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    }
}

fn pop_up(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_always_on_top(true);
        let _ = w.center();
    }
    show_main(app);
}

fn release_on_top(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_always_on_top(false);
    }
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

#[tauri::command]
fn stop_azan(app: AppHandle) {
    app.state::<Audio>().stop();
    release_on_top(&app);
}

#[tauri::command]
fn dismiss_alert(app: AppHandle) {
    release_on_top(&app);
}

#[tauri::command]
async fn test_azan(app: AppHandle) -> Result<(), String> {
    let s = current_settings(&app);
    let res = app.state::<Audio>().play(azan_path(&app, &s), s.volume);
    if let Err(e) = &res {
        log_line(&app, &format!("test azan failed: {e}"));
    }
    res.map_err(|e| format!("The azan could not play: {e}"))
}

#[tauri::command]
fn import_audio(app: AppHandle, path: String) -> Result<Settings, String> {
    let src = PathBuf::from(&path);
    audio::validate(&src)?;
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp3")
        .to_lowercase();
    let name = format!("custom_adhan.{ext}");
    let dest = settings::data_dir(&app).join(&name);
    std::fs::copy(&src, &dest).map_err(|e| e.to_string())?;
    let mut s = current_settings(&app);
    s.custom_audio = Some(name);
    save_settings(app, s)
}

#[tauri::command]
fn reset_audio(app: AppHandle) -> Result<Settings, String> {
    let mut s = current_settings(&app);
    if let Some(name) = s.custom_audio.take() {
        let _ = std::fs::remove_file(settings::data_dir(&app).join(name));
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
        app.state::<Audio>().stop();
    }
    let muted = s.muted_today();
    save_settings(app, s)?;
    Ok(muted)
}

#[tauri::command]
async fn get_autostart(app: AppHandle) -> bool {
    if store::is_packaged() {
        store::startup_enabled()
    } else {
        app.autolaunch().is_enabled().unwrap_or(false)
    }
}

#[tauri::command]
async fn set_autostart(app: AppHandle, on: bool) -> Result<bool, String> {
    if store::is_packaged() {
        store::set_startup(on)
    } else {
        let l = app.autolaunch();
        if on { l.enable() } else { l.disable() }.map_err(|e| e.to_string())?;
        Ok(l.is_enabled().unwrap_or(on))
    }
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
    if let Some(item) = app.state::<AppState>().mute_item.lock().unwrap().as_ref() {
        let _ = item.set_checked(s.muted_today());
    }
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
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

fn countdown(secs: i64) -> String {
    let secs = secs.max(0);
    format!("{}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
}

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
                app.state::<Audio>().stop();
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
                let app = tray.app_handle();
                let audio = app.state::<Audio>();
                if audio.is_playing() {
                    audio.stop();
                    release_on_top(app);
                }
                show_main(app);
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
        if s.notifications && s.azan_on("sunrise") {
            let _ = app
                .notification()
                .builder()
                .title(format!("{} {}", p.name, at))
                .body("Sunrise. The time for Subuh has ended.")
                .show();
        }
        return;
    }

    if s.notifications {
        let _ = app
            .notification()
            .builder()
            .title(format!("{} {}", p.name, at))
            .body(format!("It is time for {} prayer.", p.name))
            .show();
    }

    if s.azan_on(&p.key) && !s.muted_today() {
        let app2 = app.clone();
        let path = azan_path(app, s);
        let (vol, name) = (s.volume, p.name.clone());
        // Off the scheduler task: play() waits for the audio thread to confirm.
        std::thread::spawn(move || match app2.state::<Audio>().play(path, vol) {
            Ok(()) => log_line(&app2, &format!("{name}: azan started")),
            Err(e) => log_line(&app2, &format!("{name}: azan failed: {e}")),
        });
    }

    if s.popup {
        pop_up(app);
    }
    let _ = app.emit(
        "prayer-alert",
        Alert {
            key: p.key.clone(),
            name: p.name.clone(),
            ts: p.ts,
        },
    );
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
                let _ = app.emit("day-changed", ());
            }

            // Tray text.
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

            let _ = app.emit("tick", (now, app.state::<Audio>().is_playing()));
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
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let mut s = settings::load(&handle);

            // Start at login is on by default (first run only, user can turn it off).
            if !s.first_run_done {
                // A Store (MSIX) install uses its StartupTask, enabled in the manifest.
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

            app.manage(Audio::start());
            app.manage(AppState {
                settings: Mutex::new(s),
                triggered: Mutex::new(HashSet::new()),
                mute_item: Mutex::new(None),
                next_item: Mutex::new(None),
            });

            build_tray(&handle)?;
            start_scheduler(handle.clone());

            let from_login =
                std::env::args().any(|a| a == "--autostart") || store::launched_at_login();
            if from_login {
                #[cfg(target_os = "macos")]
                let _ = handle.set_activation_policy(tauri::ActivationPolicy::Accessory);
            } else {
                show_main(&handle);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window keeps the app running in the tray.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                hide_main(window.app_handle());
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            get_overview,
            get_schedule_for,
            stop_azan,
            dismiss_alert,
            test_azan,
            import_audio,
            reset_audio,
            toggle_mute_today,
            hide_window,
            get_autostart,
            set_autostart,
            quit_app
        ])
        .run(tauri::generate_context!())
        .expect("error while running Azan");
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
