//! Works out prayer times: MUIS table for Singapore, otherwise the
//! salah (Adhan) astronomical calculation. User offsets are added last.
use crate::muis;
use crate::settings::{Settings, PRAYERS};
use chrono::{Datelike, Duration, FixedOffset, NaiveDate, TimeZone, Utc};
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
        // MUIS and KEMENAG use Fajr 20°, Isha 18°. JAKIM is set below.
        _ => Method::Singapore,
    };
    let mut p = m.parameters();
    match method {
        // Malaysia moved Subuh from 20° to 18° (about 8 minutes later) in Nov 2019.
        "JAKIM" => p.fajr_angle = 18.0,
        // KEMENAG adds a safety margin (ihtiyat) to every prayer.
        "KEMENAG" => {
            p.method_adjustments = Adjustment::new().fajr(1).dhuhr(2).asr(1).maghrib(1).isha(1).done()
        }
        _ => {}
    }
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

/// First day of Ramadan and first day of Shawwal in the Umm al-Qura calendar.
const RAMADAN: [(&str, &str); 15] = [
    ("2026-02-18", "2026-03-20"),
    ("2027-02-08", "2027-03-09"),
    ("2028-01-28", "2028-02-26"),
    ("2029-01-16", "2029-02-14"),
    ("2030-01-05", "2030-02-04"),
    ("2030-12-26", "2031-01-24"),
    ("2031-12-16", "2032-01-14"),
    ("2032-12-04", "2033-01-03"),
    ("2033-11-23", "2033-12-23"),
    ("2034-11-12", "2034-12-12"),
    ("2035-11-01", "2035-12-01"),
    ("2036-10-21", "2036-11-19"),
    ("2037-10-10", "2037-11-09"),
    ("2038-09-30", "2038-10-29"),
    ("2039-09-19", "2039-10-19"),
];

fn in_ramadan(date: NaiveDate) -> bool {
    let d = date.format("%Y-%m-%d").to_string();
    RAMADAN.iter().any(|(from, to)| *from <= d.as_str() && d.as_str() < *to)
}

/// Calculated times for a method, with the rules that depend on place or date.
fn calculated_for(date: NaiveDate, lat: f64, lng: f64, method: &str, madhab: &str, country: &str) -> [i64; 6] {
    let mut params = params_for(method, madhab);
    // Brunei shares the JAKIM setting but still uses 20° for Subuh.
    if method == "JAKIM" && country == "BN" {
        params.fajr_angle = 20.0;
    }
    let mut t = calculated(date, lat, lng, params);
    // Umm al-Qura: Isha is 90 minutes after Maghrib, 120 in Ramadan.
    if method == "Makkah" && in_ramadan(date) {
        t[5] += 30 * 60;
    }
    t
}

/// Minutes from Fajr to sunrise and from Maghrib to Isha in the Moonsighting
/// Committee's seasonal rule, used where twilight lasts all night (UK summer).
fn seasonal_twilight(date: NaiveDate, lat: f64) -> (f64, f64) {
    let year_days = if date.leap_year() { 366 } else { 365 };
    let from_solstice = if lat >= 0.0 { 10 } else { year_days - if date.leap_year() { 173 } else { 172 } };
    let day = ((date.ordinal() as i64 + from_solstice) % year_days) as f64;
    let curve = |k: [f64; 4]| {
        let [a, b, c, d] = k.map(|v| 75.0 + v / 55.0 * lat.abs());
        let mix = |from: f64, to: f64, start: f64, len: f64| from + (to - from) / len * (day - start);
        match day {
            x if x < 91.0 => mix(a, b, 0.0, 91.0),
            x if x < 137.0 => mix(b, c, 91.0, 46.0),
            x if x < 183.0 => mix(c, d, 137.0, 46.0),
            x if x < 229.0 => mix(d, c, 183.0, 46.0),
            x if x < 275.0 => mix(c, b, 229.0, 46.0),
            _ => mix(b, a, 275.0, 91.0),
        }
    };
    (curve([28.65, 19.44, 32.74, 48.1]), curve([25.6, 2.05, -9.21, 6.14]))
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
    if params.method == Method::MoonsightingCommittee && lat.abs() < 55.0 {
        let (morning, evening) = seasonal_twilight(date, lat);
        t[0] = t[1] - (morning * 60.0) as i64;
        t[5] = t[4] + (evening * 60.0) as i64;
        return t;
    }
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
            calculated_for(
                date,
                settings.latitude,
                settings.longitude,
                &settings.method,
                &settings.madhab,
                &settings.country,
            ),
            "Calculated".into(),
        )
    };

    let is_friday = date.weekday() == chrono::Weekday::Fri;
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

/// Compared with published timetables (checked Dec 2026).
#[cfg(test)]
mod official {
    use super::*;

    /// Asserts the six times, given as local "HH:MM", are within `tol` minutes.
    fn check(place: (&str, &str, &str, f64, f64, i32), date: &str, want: &str, tol: i64) {
        let (method, madhab, country, lat, lng, utc_offset_h) = place;
        let mut s = Settings::default();
        s.location_mode = "manual".into();
        s.method = method.into();
        s.madhab = madhab.into();
        s.country = country.into();
        s.latitude = lat;
        s.longitude = lng;
        let d = NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap();
        let midnight = FixedOffset::east_opt(utc_offset_h * 3600)
            .unwrap()
            .from_local_datetime(&d.and_hms_opt(0, 0, 0).unwrap())
            .unwrap()
            .timestamp();
        let got = schedule_for(&s, d).prayers;
        for (p, w) in got.iter().zip(want.split(' ')) {
            if w == "-" {
                continue;
            }
            let (h, m) = w.split_once(':').unwrap();
            let want_min = h.parse::<i64>().unwrap() * 60 + m.parse::<i64>().unwrap();
            let got_min = (p.ts - midnight).div_euclid(60);
            assert!(
                (got_min - want_min).abs() <= tol,
                "{method} {date} {}: got {:02}:{:02}, published {w}",
                p.key,
                got_min / 60,
                got_min % 60
            );
        }
    }

    #[test]
    fn kuala_lumpur_2027() {
        // Jabatan Mufti Wilayah Persekutuan, KL and Putrajaya 2027
        let kl = ("JAKIM", "shafi", "MY", 3.139, 101.6869, 8);
        check(kl, "2027-01-01", "06:04 07:17 13:19 16:42 19:16 20:31", 2);
        check(kl, "2027-03-15", "06:11 07:19 13:25 16:33 19:27 20:35", 2);
        check(kl, "2027-06-21", "05:51 07:05 13:18 16:43 19:26 20:41", 2);
        check(kl, "2027-09-23", "05:54 07:02 13:08 16:13 19:11 20:19", 2);
        check(kl, "2027-12-01", "05:50 07:02 13:05 16:27 19:02 20:16", 2);
    }

    #[test]
    fn brunei_keeps_20_degrees() {
        let bn = ("JAKIM", "shafi", "BN", 4.9031, 114.9398, 8);
        check(bn, "2026-12-23", "05:00 - 12:20 15:42 18:14 19:29", 2);
    }

    #[test]
    fn istanbul_2027() {
        // Diyanet, Istanbul 2027
        let ist = ("Turkey", "shafi", "TR", 41.0082, 28.9784, 3);
        check(ist, "2027-01-01", "06:50 08:22 13:12 15:32 17:53 19:19", 2);
        check(ist, "2027-01-30", "06:42 08:10 13:22 16:00 18:24 19:47", 2);
    }

    #[test]
    fn jakarta() {
        // Kementerian Agama RI, Kota Jakarta, Dec 2026
        let jkt = ("KEMENAG", "shafi", "ID", -6.2088, 106.8456, 7);
        check(jkt, "2026-12-01", "04:06 - 11:45 15:10 17:58 19:13", 1);
        check(jkt, "2026-12-15", "04:10 - 11:51 15:17 18:05 19:21", 1);
        check(jkt, "2026-12-31", "04:18 - 11:59 15:25 18:13 19:28", 1);
    }

    #[test]
    fn london_midsummer() {
        // East London Mosque, 21 Jun 2026
        let ldn = ("Moonsighting", "shafi", "GB", 51.5074, -0.1278, 1);
        check(ldn, "2026-06-21", "02:40 04:40 13:07 17:25 21:25 22:43", 6);
    }

    #[test]
    fn makkah_isha_is_later_in_ramadan() {
        let gap = |d: &str| {
            let d = NaiveDate::parse_from_str(d, "%Y-%m-%d").unwrap();
            let t = calculated_for(d, 21.3891, 39.8579, "Makkah", "shafi", "SA");
            (t[5] - t[4]) / 60
        };
        assert_eq!(gap("2027-02-07"), 90);
        assert_eq!(gap("2027-02-08"), 120);
        assert_eq!(gap("2027-03-08"), 120);
        assert_eq!(gap("2027-03-09"), 90);
    }

    #[test]
    fn muis_2027_is_bundled() {
        let mut d = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
        while d.year() == 2027 {
            assert!(muis::get(d).is_some(), "{d} missing");
            d += Duration::days(1);
        }
        assert_eq!(muis::get(NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()).unwrap()[0], 5 * 60 + 44);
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
        while d <= NaiveDate::from_ymd_opt(2027, 12, 31).unwrap() {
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
