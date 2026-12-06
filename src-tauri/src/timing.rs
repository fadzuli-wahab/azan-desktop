//! Finds when each line of the azan starts in a recording, so the pop-up can
//! highlight the words as they are recited. Works offline on any recording:
//! it measures loudness, finds the pauses between lines, then fits the
//! result to the expected number of lines (12, or 14 for Subuh).
use rodio::{Decoder, Source};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Cursor};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const WIN: f64 = 0.05; // seconds per loudness window

/// Lines in a regular azan, and in Subuh (adds "As-salatu khairum minan naum" twice).
pub const LINES: usize = 12;
pub const LINES_SUBUH: usize = 14;

type Cache = HashMap<(Option<PathBuf>, usize), Vec<f64>>;
static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

/// Forget timings, e.g. after the user picks a new recording with the same file name.
pub fn clear() {
    *CACHE.lock().unwrap() = None;
}

/// Start time in seconds of each line. `path` None = the bundled azan.
pub fn starts(path: Option<&Path>, bundled: &'static [u8], lines: usize) -> Vec<f64> {
    let key = (path.map(Path::to_path_buf), lines);
    if let Some(v) = CACHE.lock().unwrap().get_or_insert_with(HashMap::new).get(&key) {
        return v.clone();
    }
    let env = match path {
        Some(p) => File::open(p)
            .ok()
            .and_then(|f| Decoder::new(BufReader::new(f)).ok())
            .map(envelope),
        None => Decoder::new(Cursor::new(bundled)).ok().map(envelope),
    }
    .unwrap_or_default();
    let v = fit(segments(&env), lines, env.len() as f64 * WIN);
    CACHE.lock().unwrap().get_or_insert_with(HashMap::new).insert(key, v.clone());
    v
}

/// Loudness (RMS) per 50 ms window, all channels mixed.
fn envelope<S: Source<Item = i16>>(src: S) -> Vec<f32> {
    let per = ((src.sample_rate() as f64 * WIN) as usize * src.channels() as usize).max(1);
    let mut out = Vec::new();
    let (mut acc, mut k) = (0f64, 0usize);
    for s in src {
        let v = s as f64 / 32768.0;
        acc += v * v;
        k += 1;
        if k == per {
            out.push((acc / k as f64).sqrt() as f32);
            acc = 0.0;
            k = 0;
        }
    }
    out
}

/// Sung stretches as (start, end) seconds.
fn segments(env: &[f32]) -> Vec<(f64, f64)> {
    if env.len() < 10 {
        return vec![];
    }
    // dB, smoothed over 0.25 s
    let db: Vec<f64> = env.iter().map(|r| 20.0 * ((*r as f64) + 1e-9).log10()).collect();
    let sm: Vec<f64> = (0..db.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(2), (i + 3).min(db.len()));
            db[a..b].iter().sum::<f64>() / (b - a) as f64
        })
        .collect();
    let mut sorted = sm.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let pct = |p: f64| sorted[((sorted.len() - 1) as f64 * p) as usize];
    let thr = (pct(0.1) + pct(0.9)) / 2.0;

    let mut segs: Vec<(f64, f64)> = Vec::new();
    let mut start: Option<usize> = None;
    for (i, v) in sm.iter().enumerate() {
        match (start, *v > thr) {
            (None, true) => start = Some(i),
            (Some(s), false) => {
                segs.push((s as f64 * WIN, i as f64 * WIN));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        segs.push((s as f64 * WIN, sm.len() as f64 * WIN));
    }
    // Join stretches split by a short dip, then drop clicks and breaths.
    let mut joined: Vec<(f64, f64)> = Vec::new();
    for s in segs {
        match joined.last_mut() {
            Some(last) if s.0 - last.1 < 0.35 => last.1 = s.1,
            _ => joined.push(s),
        }
    }
    joined.retain(|(a, b)| b - a >= 0.4);
    joined
}

/// Merges or splits sung stretches until there is one per line.
fn fit(mut segs: Vec<(f64, f64)>, n: usize, dur: f64) -> Vec<f64> {
    if segs.is_empty() {
        return (0..n).map(|i| dur * i as f64 / n as f64).collect();
    }
    while segs.len() > n {
        let i = (0..segs.len() - 1)
            .min_by(|&a, &b| {
                let ga = segs[a + 1].0 - segs[a].1;
                let gb = segs[b + 1].0 - segs[b].1;
                ga.partial_cmp(&gb).unwrap()
            })
            .unwrap();
        segs[i].1 = segs[i + 1].1;
        segs.remove(i + 1);
    }
    while segs.len() < n {
        let i = (0..segs.len())
            .max_by(|&a, &b| {
                (segs[a].1 - segs[a].0).partial_cmp(&(segs[b].1 - segs[b].0)).unwrap()
            })
            .unwrap();
        let (a, b) = segs[i];
        let mid = (a + b) / 2.0;
        segs[i] = (a, mid);
        segs.insert(i + 1, (mid, b));
    }
    segs.into_iter().map(|(a, _)| a).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_azan_has_twelve_lines() {
        let bytes: &'static [u8] = include_bytes!("../resources/adhan.mp3");
        let env = Decoder::new(Cursor::new(bytes)).map(envelope).unwrap();
        let segs = segments(&env);
        println!("{} sung stretches: {:?}", segs.len(), segs);
        assert_eq!(segs.len(), LINES, "{segs:?}");
        let s = starts(None, bytes, LINES);
        assert!(s.windows(2).all(|w| w[0] < w[1]));
        assert!(s[0] < 2.0 && s[11] > 70.0, "{s:?}");
    }

    #[test]
    fn fit_merges_and_splits() {
        let segs = vec![(0.0, 1.0), (1.1, 2.0), (3.0, 4.0)];
        assert_eq!(fit(segs.clone(), 2, 4.0), vec![0.0, 3.0]);
        assert_eq!(fit(segs, 4, 4.0).len(), 4);
        assert_eq!(fit(vec![], 3, 9.0), vec![0.0, 3.0, 6.0]);
    }
}
