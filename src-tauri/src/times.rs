//! Works out prayer times: MUIS table for Singapore, otherwise the
//! salah (Adhan) astronomical calculation. User offsets are added last.
use crate::muis;
use crate::settings::{Settings, PRAYERS};
use chrono::{Duration, FixedOffset, NaiveDate, TimeZone, Utc};
use salah::prelude::*;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct PrayerTime {
    pub key: String,
    pub name: String,
    /// Unix seconds
    pub ts: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DaySchedule {
    pub date: String,
    pub source: String,
    /// True when MUIS times are wanted but the official table lacks this date.
    pub estimated: bool,
    pub prayers: Vec<PrayerTime>,
}

/// Minutes added to the 20°/18° calculation so it lines up with MUIS
/// when the official table has run out (fajr..isha). Checked against
/// MUIS 2024-2026 (`cargo test print_muis_vs_calc -- --ignored`): the
/// calculation is never more than 1 minute later than MUIS, and about half
/// the days match exactly, so no adjustment is needed.
const SG_FALLBACK_ADJ: [i64; 6] = [0, 0, 0, 0, 0, 0];

pub fn sg_offset() -> FixedOffset {
    FixedOffset::east_opt(8 * 3600).unwrap()
}

pub fn params_for(method: &str, madhab: &str) -> Parameters {
    let m = match method {
        "MWL" => Method::MuslimWorldLeague,
        "ISNA" => Method::NorthAmerica,
        "Egypt" => Method::Egyptian,
        "Makkah" => Method::UmmAlQura,
        "Karachi" => Method::Karachi,
        "Dubai" => Method::Dubai,
        "Kuwait" => Method::Kuwait,
        "Qatar" => Method::Qatar,
        "Tehran" => Method::Tehran,
        "Turkey" => Method::Turkey,
        "Moonsighting" => Method::MoonsightingCommittee,
        // MUIS, JAKIM and KEMENAG all use Fajr 20°, Isha 18°.
        _ => Method::Singapore,
    };
    let mut p = m.parameters();
    p.madhab = if madhab == "hanafi" {
        Madhab::Hanafi
    } else {
        Madhab::Shafi
    };
    p
}

fn raw_times(date: NaiveDate, lat: f64, lng: f64, params: Parameters) -> Option<[i64; 6]> {
    // salah panics when the sun never reaches the angle (high latitudes in summer).
    std::panic::catch_unwind(|| {
        let t = PrayerTimes::new(date, Coordinates::new(lat, lng), params);
        [
            t.time(Prayer::Fajr).timestamp(),
            t.time(Prayer::Sunrise).timestamp(),
            t.time(Prayer::Dhuhr).timestamp(),
            t.time(Prayer::Asr).timestamp(),
            t.time(Prayer::Maghrib).timestamp(),
            t.time(Prayer::Isha).timestamp(),
        ]
    })
    .ok()
}

fn calculated(date: NaiveDate, lat: f64, lng: f64, params: Parameters) -> [i64; 6] {
    if let Some(t) = raw_times(date, lat, lng, params) {
        return t;
    }
    // Fallback: one-seventh of the night rule for Fajr and Isha.
    let mut shallow = params;
    shallow.fajr_angle = 6.0;
    shallow.isha_angle = 6.0;
    shallow.isha_interval = 0;
    let lat2 = lat.clamp(-60.0, 60.0);
    let mut t = raw_times(date, lat, lng, shallow)
        .or_else(|| raw_times(date, lat2, lng, shallow))
        .unwrap_or_else(|| {
            let noon = date.and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp() - (lng / 15.0 * 3600.0) as i64;
            [noon - 6 * 3600, noon - 5 * 3600, noon, noon + 3 * 3600, noon + 6 * 3600, noon + 7 * 3600]
        });
    let night = (t[1] + 86400) - t[4];
    t[0] = t[1] - night / 7;
    t[5] = t[4] + night / 7;
    t
}

pub fn uses_muis(settings: &Settings) -> bool {
    settings.method == "MUIS" || settings.location_mode == "singapore"
}

const SG_LAT: f64 = 1.3521;
const SG_LNG: f64 = 103.8198;

/// The date "today" means for these settings (Singapore date in MUIS mode).
pub fn today(settings: &Settings) -> NaiveDate {
    if uses_muis(settings) {
        Utc::now().with_timezone(&sg_offset()).date_naive()
    } else {
        chrono::Local::now().date_naive()
    }
}

pub fn schedule_for(settings: &Settings, date: NaiveDate) -> DaySchedule {
    let mut estimated = false;
    let (raw, source): ([i64; 6], String) = if uses_muis(settings) {
        let mut ts = match muis::get(date) {
            Some(mins) => {
                let midnight = sg_offset()
                    .from_local_datetime(&date.and_hms_opt(0, 0, 0).unwrap())
                    .unwrap()
                    .timestamp();
                let mut ts = [0i64; 6];
                for i in 0..6 {
                    ts[i] = midnight + mins[i] as i64 * 60;
                }
                ts
            }
            None => {
                estimated = true;
                let mut ts = calculated(date, SG_LAT, SG_LNG, params_for("MUIS", "shafi"));
                for i in 0..6 {
                    ts[i] += SG_FALLBACK_ADJ[i] * 60;
                }
                ts
            }
        };
        // MUIS publishes Shafi'i Asr only; Hanafi users get a calculated Asr.
        if settings.madhab == "hanafi" {
            let h = calculated(date, SG_LAT, SG_LNG, params_for("MUIS", "hanafi"));
            ts[3] = h[3] + SG_FALLBACK_ADJ[3] * 60;
        }
        let label = if estimated {
            "Estimated times. Official MUIS timetable not yet loaded"
        } else if settings.madhab == "hanafi" {
            "MUIS timetable, Hanafi Asr calculated"
        } else {
            "MUIS official timetable"
        };
        (ts, label.into())
    } else {
        (
            calculated(
                date,
                settings.latitude,
                settings.longitude,
                params_for(&settings.method, &settings.madhab),
            ),
            "Calculated".into(),
        )
    };

    let is_friday = chrono::Datelike::weekday(&date) == chrono::Weekday::Fri;
    let prayers = PRAYERS
        .iter()
        .enumerate()
        .map(|(i, key)| PrayerTime {
            key: key.to_string(),
            name: settings.display_name(key, is_friday).to_string(),
            ts: raw[i] + settings.offset(key) * 60,
        })
        .collect();

    DaySchedule {
        date: date.format("%Y-%m-%d").to_string(),
        source,
        estimated,
        prayers,
    }
}

/// Prayers from yesterday, today and tomorrow, sorted by time.
pub fn upcoming_window(settings: &Settings) -> Vec<PrayerTime> {
    let d = today(settings);
    let mut all: Vec<PrayerTime> = [d - Duration::days(1), d, d + Duration::days(1)]
        .iter()
        .flat_map(|day| schedule_for(settings, *day).prayers)
        .collect();
    all.sort_by_key(|p| p.ts);
    all
}

pub fn next_prayer(settings: &Settings, now: i64) -> Option<PrayerTime> {
    upcoming_window(settings).into_iter().find(|p| p.ts > now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculated_order() {
        let mut s = Settings::default();
        s.method = "MWL".into();
        s.latitude = 51.5;
        s.longitude = -0.12;
        s.method = "MWL".into();
        let d = NaiveDate::from_ymd_opt(2026, 6, 1).unwrap();
        let sch = schedule_for(&s, d);
        let ts: Vec<i64> = sch.prayers.iter().map(|p| p.ts).collect();
        assert!(ts.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn high_latitude_does_not_panic() {
        let mut s = Settings::default();
        s.method = "MWL".into();
        s.latitude = 69.6;
        s.longitude = 18.9;
        s.method = "MWL".into();
        let d = NaiveDate::from_ymd_opt(2026, 6, 21).unwrap();
        let _ = schedule_for(&s, d);
    }

    #[test]
    fn offsets_apply() {
        let mut s = Settings::default();
        s.method = "MWL".into();
        let d = NaiveDate::from_ymd_opt(2026, 6, 1).unwrap();
        let a = schedule_for(&s, d).prayers[3].ts;
        s.offsets.insert("asr".into(), 2);
        let b = schedule_for(&s, d).prayers[3].ts;
        assert_eq!(b - a, 120);
    }

    #[test]
    fn hanafi_asr_later_in_singapore() {
        let mut s = Settings::default();
        let d = NaiveDate::from_ymd_opt(2030, 3, 1).unwrap();
        let a = schedule_for(&s, d).prayers[3].ts;
        s.madhab = "hanafi".into();
        let b = schedule_for(&s, d).prayers[3].ts;
        assert!(b - a > 30 * 60);
    }

    #[test]
    fn next_exists() {
        let s = Settings::default();
        assert!(next_prayer(&s, Utc::now().timestamp()).is_some());
    }
}

#[cfg(test)]
mod calibrate {
    use super::*;
    #[test]
    #[ignore]
    fn print_muis_vs_calc() {
        let mut d = NaiveDate::from_ymd_opt(2024, 1, 1).unwrap();
        let mut diffs: Vec<Vec<i64>> = vec![vec![]; 6];
        while d <= NaiveDate::from_ymd_opt(2026, 12, 31).unwrap() {
            if let Some(m) = muis::get(d) {
                let midnight = sg_offset().from_local_datetime(&d.and_hms_opt(0, 0, 0).unwrap()).unwrap().timestamp();
                let c = calculated(d, SG_LAT, SG_LNG, params_for("MUIS", "shafi"));
                for i in 0..6 {
                    diffs[i].push((midnight + m[i] as i64 * 60 - c[i]) / 60);
                }
            }
            d = d + Duration::days(1);
        }
        for (i, v) in diffs.iter_mut().enumerate() {
            v.sort();
            let mean = v.iter().sum::<i64>() as f64 / v.len() as f64;
            let mut hist = std::collections::BTreeMap::new();
            for x in v.iter() { *hist.entry(*x).or_insert(0) += 1; }
            println!("{i}: n={} mean={mean:.2} median={} hist={:?}", v.len(), v[v.len() / 2], hist);
        }
    }
}
