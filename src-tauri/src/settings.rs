//! User settings, stored as JSON in the app data folder.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

pub const PRAYERS: [&str; 6] = ["fajr", "sunrise", "dhuhr", "asr", "maghrib", "isha"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// "auto" (follow the computer's time zone) or "manual" (city chosen by the user).
    /// Older builds used "singapore" / "custom".
    pub location_mode: String,
    pub city: String,
    /// ISO country code of the city
    pub country: String,
    pub latitude: f64,
    pub longitude: f64,
    /// Calculation method key, see times::params_for
    pub method: String,
    /// "shafi" or "hanafi"
    pub madhab: String,
    /// Minutes added to each prayer (can be negative)
    pub offsets: BTreeMap<String, i32>,
    /// Play the azan for this prayer
    pub azan_enabled: BTreeMap<String, bool>,
    /// 0.0 - 1.0
    pub volume: f32,
    /// File name of the imported MP3 inside the app data folder
    pub custom_audio: Option<String>,
    /// Optional separate recording for Subuh (with "As-salatu khairum minan naum")
    pub custom_audio_fajr: Option<String>,
    /// Line start times the user tapped in "Sync words", by recording file name
    pub line_timings: BTreeMap<String, Vec<f64>>,
    /// Bring the window to the front at prayer time
    pub popup: bool,
    pub notifications: bool,
    /// Days added to the Hijri date (-2..2)
    pub hijri_offset: i32,
    /// "malay" (Subuh, Zohor...) or "english" (Fajr, Dhuhr...)
    pub names: String,
    pub use_24h: bool,
    /// Look of the app: kaca, sejuk, malam, zellige, kampung
    pub theme: String,
    /// Date (YYYY-MM-DD) for which all azans are muted
    pub muted_date: Option<String>,
    pub first_run_done: bool,
    /// Show the "before work or study" dua when the app starts
    pub dua_on_start: bool,
    /// Android TV: no screensaver while the app is open
    pub tv_keep_on: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let mut offsets = BTreeMap::new();
        let mut azan = BTreeMap::new();
        for p in PRAYERS {
            offsets.insert(p.to_string(), 0);
            azan.insert(p.to_string(), p != "sunrise");
        }
        Settings {
            location_mode: "auto".into(),
            city: "Singapore".into(),
            country: "SG".into(),
            latitude: 1.3521,
            longitude: 103.8198,
            method: "MUIS".into(),
            madhab: "shafi".into(),
            offsets,
            azan_enabled: azan,
            volume: 0.8,
            custom_audio: None,
            custom_audio_fajr: None,
            line_timings: BTreeMap::new(),
            popup: true,
            notifications: true,
            hijri_offset: 0,
            names: "malay".into(),
            use_24h: false,
            theme: "kaca".into(),
            muted_date: None,
            first_run_done: false,
            dua_on_start: true,
            tv_keep_on: false,
        }
    }
}

impl Settings {
    pub fn offset(&self, prayer: &str) -> i64 {
        *self.offsets.get(prayer).unwrap_or(&0) as i64
    }

    pub fn azan_on(&self, prayer: &str) -> bool {
        *self.azan_enabled.get(prayer).unwrap_or(&(prayer != "sunrise"))
    }

    pub fn muted_today(&self) -> bool {
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        self.muted_date.as_deref() == Some(today.as_str())
    }

    pub fn display_name(&self, prayer: &str, is_friday: bool) -> &'static str {
        let malay = self.names != "english";
        match (prayer, malay) {
            ("fajr", true) => "Subuh",
            ("fajr", false) => "Fajr",
            ("sunrise", true) => "Syuruk",
            ("sunrise", false) => "Sunrise",
            ("dhuhr", _) if is_friday => {
                if malay {
                    "Jumaat"
                } else {
                    "Jumu'ah"
                }
            }
            ("dhuhr", true) => "Zohor",
            ("dhuhr", false) => "Dhuhr",
            ("asr", true) => "Asar",
            ("asr", false) => "Asr",
            ("maghrib", _) => "Maghrib",
            ("isha", true) => "Isyak",
            ("isha", false) => "Isha",
            _ => "Prayer",
        }
    }
}

pub fn data_dir(app: &AppHandle) -> PathBuf {
    let dir = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("azan-desktop"));
    let _ = fs::create_dir_all(&dir);
    dir
}

fn settings_path(app: &AppHandle) -> PathBuf {
    data_dir(app).join("settings.json")
}

pub fn load(app: &AppHandle) -> Settings {
    fs::read_to_string(settings_path(app))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    fs::write(settings_path(app), json).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_json_uses_defaults() {
        let s: Settings = serde_json::from_str(r#"{"volume":0.5}"#).unwrap();
        assert_eq!(s.volume, 0.5);
        assert_eq!(s.location_mode, "auto");
        assert_eq!(s.method, "MUIS");
        assert!(s.azan_on("fajr"));
        assert!(!s.azan_on("sunrise"));
    }

    #[test]
    fn names() {
        let mut s = Settings::default();
        assert_eq!(s.display_name("fajr", false), "Subuh");
        assert_eq!(s.display_name("dhuhr", true), "Jumaat");
        s.names = "english".into();
        assert_eq!(s.display_name("isha", false), "Isha");
    }
}
