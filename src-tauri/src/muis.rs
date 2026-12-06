//! Official MUIS (Singapore) prayer timetable from data.gov.sg
//! (collection 2312, Singapore Open Data Licence). Times are Singapore time (UTC+8).
//!
//! Three layers, newest wins:
//! 1. the copy bundled into the app at build time,
//! 2. a cached copy in the app data folder,
//! 3. a fresh download from this app's GitHub repo, which a monthly
//!    GitHub Action keeps in step with data.gov.sg. MUIS publishes a new
//!    year's timetable each year, so users get it without a new release.
//!
//! File format (made by scripts/fetch-assets.mjs):
//! date,fajr,sunrise,dhuhr,asr,maghrib,isha
//! 2026-01-01,05:44,07:08,13:10,16:34,19:11,20:26
use chrono::NaiveDate;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{OnceLock, RwLock};
use std::time::Duration;

const BUNDLED: &str = include_str!("../resources/muis.csv");
pub const REMOTE_URL: &str =
    "https://raw.githubusercontent.com/fadzuli-wahab/azan-desktop/main/src-tauri/resources/muis.csv";

/// Minutes after midnight (Singapore time) for the 6 times of one day.
pub type DayMinutes = [u32; 6];

fn parse_hm(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    if h > 23 || m > 59 {
        return None;
    }
    Some(h * 60 + m)
}

pub fn parse(csv: &str) -> HashMap<NaiveDate, DayMinutes> {
    let mut map = HashMap::new();
    for line in csv.lines().skip(1) {
        let cols: Vec<&str> = line.split(',').collect();
        if cols.len() < 7 {
            continue;
        }
        let Ok(date) = NaiveDate::parse_from_str(cols[0].trim(), "%Y-%m-%d") else {
            continue;
        };
        let mut day = [0u32; 6];
        let mut ok = true;
        for i in 0..6 {
            match parse_hm(cols[i + 1]) {
                Some(v) => day[i] = v,
                None => ok = false,
            }
        }
        // Times must run in order through the day.
        if ok && day.windows(2).all(|w| w[0] < w[1]) {
            map.insert(date, day);
        }
    }
    map
}

fn table() -> &'static RwLock<HashMap<NaiveDate, DayMinutes>> {
    static TABLE: OnceLock<RwLock<HashMap<NaiveDate, DayMinutes>>> = OnceLock::new();
    TABLE.get_or_init(|| RwLock::new(parse(BUNDLED)))
}

fn merge(rows: HashMap<NaiveDate, DayMinutes>) {
    if let Ok(mut t) = table().write() {
        t.extend(rows);
    }
}

/// Adds the cached download, if there is one.
pub fn load_cache(path: &Path) {
    if let Ok(text) = std::fs::read_to_string(path) {
        merge(parse(&text));
    }
}

/// Downloads the latest timetable and caches it. Returns the number of days loaded.
pub fn refresh(cache_path: &Path) -> Result<usize, String> {
    let text = ureq::get(REMOTE_URL)
        .timeout(Duration::from_secs(30))
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())?;
    let rows = parse(&text);
    if rows.len() < 300 {
        return Err(format!("only {} rows", rows.len()));
    }
    let n = rows.len();
    let _ = std::fs::write(cache_path, &text);
    merge(rows);
    Ok(n)
}

pub fn get(date: NaiveDate) -> Option<DayMinutes> {
    table().read().ok()?.get(&date).copied()
}

/// Last date covered by the timetable.
pub fn last_date() -> Option<NaiveDate> {
    table().read().ok()?.keys().max().copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rows() {
        let m = parse("date,fajr,sunrise,dhuhr,asr,maghrib,isha\n2026-01-01,05:44,07:08,13:10,16:34,19:11,20:26\nbad,row\n2026-01-02,05:44,07:08,01:10,16:34,19:11,20:26\n");
        let d = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        assert_eq!(m.get(&d).unwrap()[2], 13 * 60 + 10);
        // second row has dhuhr out of order, rejected
        assert_eq!(m.len(), 1);
    }
}
