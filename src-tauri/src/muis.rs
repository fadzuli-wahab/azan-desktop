//! Official MUIS (Singapore) prayer timetable, bundled from data.gov.sg
//! (collection 2312, Singapore Open Data Licence). Times are Singapore time (UTC+8).
//!
//! File format (made by scripts/fetch-assets.mjs):
//! date,fajr,sunrise,dhuhr,asr,maghrib,isha
//! 2026-01-01,05:44,07:08,13:10,16:34,19:11,20:26
use chrono::NaiveDate;
use std::collections::HashMap;
use std::sync::OnceLock;

const BUNDLED: &str = include_str!("../resources/muis.csv");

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
        if ok {
            map.insert(date, day);
        }
    }
    map
}

fn table() -> &'static HashMap<NaiveDate, DayMinutes> {
    static TABLE: OnceLock<HashMap<NaiveDate, DayMinutes>> = OnceLock::new();
    TABLE.get_or_init(|| parse(BUNDLED))
}

pub fn get(date: NaiveDate) -> Option<DayMinutes> {
    table().get(&date).copied()
}

/// Last date covered by the bundled timetable.
pub fn last_date() -> Option<NaiveDate> {
    table().keys().max().copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rows() {
        let m = parse("date,fajr,sunrise,dhuhr,asr,maghrib,isha\n2026-01-01,05:44,07:08,13:10,16:34,19:11,20:26\nbad,row\n");
        let d = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        assert_eq!(m.get(&d).unwrap()[2], 13 * 60 + 10);
        assert_eq!(m.len(), 1);
    }
}
