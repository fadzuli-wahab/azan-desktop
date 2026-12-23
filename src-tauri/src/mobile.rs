//! Phones (Android): there is no tray and the app can be closed at any time,
//! so each prayer's notification is scheduled ahead with the system alarm.
//! The "azan" channel plays the bundled azan (res/raw/adhan.mp3) as its sound.
//! When the app is open at prayer time it cancels that notification and plays
//! the azan itself (with the highlighted words and the user's own recording).
use crate::settings::Settings;
use crate::times::{self, PrayerTime};
use chrono::{Duration, Local, TimeZone};
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::{NotificationExt, Schedule};

/// How many days ahead to schedule. Refreshed every time the app opens,
/// settings change, or the day changes while it is open.
const DAYS_AHEAD: i64 = 7;

/// A TV has no notification sounds, so the native side sets its own alarms
/// from widget.json (android/tv/AzanTv.kt). Look further ahead there: nothing
/// else brings the user back to the app.
const DAYS_AHEAD_TV: i64 = 120;

/// The native side leaves these marker files in the app data folder.
fn marker(app: &AppHandle, name: &str) -> bool {
    crate::settings::data_dir(app).join(name).exists()
}

pub fn is_tv(app: &AppHandle) -> bool {
    marker(app, "tv")
}

/// On a TV, and another app (or the home screen) is showing.
pub fn tv_in_background(app: &AppHandle) -> bool {
    is_tv(app) && !marker(app, "tv-front")
}

fn id_for(p: &PrayerTime) -> i32 {
    (p.ts / 60) as i32
}

pub fn setup(app: &AppHandle) {
    if is_tv(app) {
        return;
    }
    let app = app.clone();
    // Off the setup thread: these calls wait for the Android side.
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(2));
        let n = app.notification();
        #[cfg(target_os = "android")]
        {
            use tauri_plugin_notification::{Channel, Importance, Visibility};
            let _ = n.create_channel(
                Channel::builder("azan", "Azan")
                    .description("The azan at each prayer time")
                    .sound("adhan")
                    .importance(Importance::High)
                    .visibility(Visibility::Public)
                    .vibration(true)
                    .build(),
            );
            let _ = n.create_channel(
                Channel::builder("quiet", "While the app is open")
                    .description("Shown when the app plays the azan itself")
                    .importance(Importance::Low)
                    .build(),
            );
            let _ = n.create_channel(
                Channel::builder("times", "Prayer reminders")
                    .description("Prayer time reminders without the azan")
                    .importance(Importance::Default)
                    .build(),
            );
        }
        let _ = n.request_permission();
        let s = app.state::<crate::AppState>().settings.lock().unwrap().clone();
        schedule(&app, &s);
    });
}

/// Replaces all pending prayer notifications with the next few days'.
pub fn schedule(app: &AppHandle, s: &Settings) {
    write_widget_data(app, s);
    if is_tv(app) {
        return;
    }
    let n = app.notification();
    let _ = n.cancel_all();
    let now = chrono::Utc::now().timestamp();
    let today = times::today(s);
    for day in 0..DAYS_AHEAD {
        let date = today + Duration::days(day);
        for p in times::schedule_for(s, date).prayers {
            if p.ts <= now + 5 {
                continue;
            }
            let azan = p.key != "sunrise" && s.azan_on(&p.key) && !(day == 0 && s.muted_today());
            let reminder = s.notifications && (p.key != "sunrise" || s.azan_on("sunrise"));
            if !azan && !reminder {
                continue;
            }
            let Ok(date) = time::OffsetDateTime::from_unix_timestamp(p.ts) else { continue };
            let at = Local
                .timestamp_opt(p.ts, 0)
                .single()
                .map(|t| if s.use_24h { t.format("%H:%M") } else { t.format("%-I:%M %p") }.to_string())
                .unwrap_or_default();
            let body = if p.key == "sunrise" {
                "Sunrise. The time for Subuh has ended.".to_string()
            } else {
                format!("It is time for {} prayer.", p.name)
            };
            let mut b = n
                .builder()
                .id(id_for(&p))
                .title(format!("{} {}", p.name, at))
                .body(body)
                .channel_id(if azan { "azan" } else { "times" })
                .schedule(Schedule::At { date, repeating: false, allow_while_idle: true });
            if azan {
                b = b.sound("adhan");
            }
            let _ = b.show();
        }
    }
}

/// The app is open and will play this azan itself.
pub fn cancel(app: &AppHandle, p: &PrayerTime) {
    if is_tv(app) {
        return;
    }
    let _ = app.notification().cancel(vec![id_for(p)]);
}

/// Shown at prayer time when the app is open and plays the azan itself.
pub fn show_now(app: &AppHandle, title: String, body: String) {
    if is_tv(app) {
        return;
    }
    let _ = app.notification().builder().title(title).body(body).channel_id("quiet").show();
}

/// The app could not play the azan itself: use the notification sound instead.
pub fn azan_now(app: &AppHandle, name: String) {
    if is_tv(app) {
        return;
    }
    let _ = app
        .notification()
        .builder()
        .title(name.clone())
        .body(format!("It is time for {name} prayer."))
        .channel_id("azan")
        .sound("adhan")
        .show();
}

/// The home-screen widgets (native Android code, android/widget/) read the
/// next few days' times from this file, so they work while the app is closed.
fn write_widget_data(app: &AppHandle, s: &Settings) {
    let today = times::today(s);
    let ahead = if is_tv(app) { DAYS_AHEAD_TV } else { DAYS_AHEAD };
    let days: Vec<serde_json::Value> = (0..ahead)
        .map(|d| {
            let day = times::schedule_for(s, today + Duration::days(d));
            serde_json::json!({
                "date": day.date,
                "prayers": day.prayers.iter().map(|p| serde_json::json!({
                    "key": p.key, "name": p.name, "ts": p.ts,
                    "azan": p.key != "sunrise" && s.azan_on(&p.key) && !(d == 0 && s.muted_today()),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let data = serde_json::json!({ "city": s.city, "use_24h": s.use_24h, "volume": s.volume, "days": days });
    let path = crate::settings::data_dir(app).join("widget.json");
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, data.to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
    println!("widget data: {}", path.display());
}
