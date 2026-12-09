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

/// Result of analysing a recording right after it is chosen.
#[derive(serde::Serialize, Clone)]
pub struct Analysis {
    pub lines: usize,
    /// The lines were matched to the azan's pattern with confidence
    pub confident: bool,
    pub duration: f64,
}

/// Analyses a recording and reports how well its lines were found.
pub fn analyse(path: &Path, lines: usize) -> Analysis {
    let env = File::open(path)
        .ok()
        .and_then(|f| Decoder::new(BufReader::new(f)).ok())
        .map(envelope)
        .unwrap_or_default();
    let duration = env.len() as f64 * WIN;
    let found = detect(&env, lines);
    let confident = found.as_ref().is_some_and(|st| {
        // Paired lines should be of similar length.
        let mut d: Vec<f64> = st.windows(2).map(|w| w[1] - w[0]).collect();
        d.push(duration - st[st.len() - 1]);
        let pairs = (0..lines.saturating_sub(2)).step_by(2);
        let err: f64 = pairs.clone().map(|i| (d[i + 1] / d[i]).ln().abs()).sum::<f64>()
            / pairs.count().max(1) as f64;
        err < 0.35 && duration > 30.0
    });
    let v = found.unwrap_or_else(|| fit(segments(&env), lines, duration));
    CACHE
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert((Some(path.to_path_buf()), lines), v);
    Analysis { lines, confident, duration }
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
    let v = detect(&env, lines).unwrap_or_else(|| fit(segments(&env), lines, env.len() as f64 * WIN));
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

/// Smoothed loudness in dB.
fn smooth_db(env: &[f32], k: usize) -> Vec<f64> {
    let db: Vec<f64> = env.iter().map(|r| 20.0 * ((*r as f64) + 1e-9).log10()).collect();
    let h = k / 2;
    (0..db.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(h), (i + h + 1).min(db.len()));
            db[a..b].iter().sum::<f64>() / (b - a) as f64
        })
        .collect()
}

/// Finds line starts using the shape of the azan: most lines come in pairs
/// that are sung to similar lengths (Allahu akbar x2, the two shahadas,
/// Hayya 'ala x2, and Subuh's extra line). Candidate breaks are the dips in
/// loudness; the best set of breaks is the one with the deepest dips whose
/// paired lines have the most similar lengths. Works with echo, background
/// noise and reciters who leave almost no pause between lines.
fn detect(env: &[f32], n: usize) -> Option<Vec<f64>> {
    if env.len() < 40 {
        return None;
    }
    let sm = smooth_db(env, 7);
    let mut sorted = sm.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let pct = |p: f64| sorted[((sorted.len() - 1) as f64 * p) as usize];
    let (lo, hi) = (pct(0.1), pct(0.9));
    let range = (hi - lo).max(1.0);
    let thr = (lo + hi) / 2.0;
    let first = sm.iter().position(|v| *v > thr)?;
    let last = sm.len() - 1 - sm.iter().rev().position(|v| *v > thr)?;

    // Candidate breaks: local minima, scored by how deep the dip is.
    let r = (0.5 / WIN) as usize;
    let p = (3.0 / WIN) as usize;
    let mut cands: Vec<(usize, f64)> = Vec::new();
    for min_prom in [2.0, 1.0] {
        cands.clear();
        for i in first + 1..last {
            let w = &sm[i.saturating_sub(r).max(first)..(i + r + 1).min(last)];
            if sm[i] > w.iter().cloned().fold(f64::INFINITY, f64::min) {
                continue;
            }
            let l = sm[i.saturating_sub(p).max(first)..i].iter().cloned().fold(f64::MIN, f64::max);
            let rr = sm[i + 1..(i + p + 1).min(last + 1)].iter().cloned().fold(f64::MIN, f64::max);
            let prom = l.min(rr) - sm[i];
            if prom < min_prom {
                continue;
            }
            match cands.last_mut() {
                Some(c) if i - c.0 < r => {
                    if prom > c.1 {
                        *c = (i, prom);
                    }
                }
                _ => cands.push((i, prom)),
            }
        }
        if cands.len() + 1 >= n {
            break;
        }
    }
    if cands.len() + 1 < n {
        return None;
    }

    // Points: start, candidates, end. Choose n-1 inner breaks.
    let mut pos = vec![first];
    let mut prom = vec![0.0];
    for (i, pr) in &cands {
        pos.push(*i);
        prom.push(pr / range);
    }
    pos.push(last);
    prom.push(0.0);
    let c = pos.len();
    let min_len = (1.0 / WIN) as usize;
    // Second line of each pair, compared with the line before it.
    let paired: Vec<bool> = (0..n).map(|s| s % 2 == 1 && s + 3 <= n).collect();
    const COST: f64 = 0.35; // a break must be a real dip to be worth taking
    const PAIR: f64 = 1.0; // weight for similar lengths within a pair

    // dp[(e, i)] = best score with segment ending at point e, previous break at i.
    let mut back: Vec<HashMap<(usize, usize), usize>> = Vec::with_capacity(n);
    // Segment 0 starts at point 0.
    let mut layer: HashMap<(usize, usize), (f64, usize)> = HashMap::new();
    for e in 1..c {
        let last_seg = n == 1;
        if (e == c - 1) != last_seg || pos[e] - pos[0] < min_len {
            continue;
        }
        let sc = if e == c - 1 { 0.0 } else { prom[e] - COST };
        layer.insert((e, 0), (sc, usize::MAX));
    }
    back.push(layer.iter().map(|(k, v)| (*k, v.1)).collect());
    let mut dp = layer;
    for s in 1..n {
        let mut next: HashMap<(usize, usize), (f64, usize)> = HashMap::new();
        for (&(i, j), &(v, _)) in &dp {
            for e in i + 1..c {
                let is_last = s == n - 1;
                if (e == c - 1) != is_last {
                    continue;
                }
                let d = pos[e] - pos[i];
                if d < min_len {
                    continue;
                }
                let mut sc = v + if e == c - 1 { 0.0 } else { prom[e] - COST };
                if paired.get(s) == Some(&true) {
                    let pd = (pos[i] - pos[j]) as f64;
                    sc -= PAIR * ((d as f64) / pd).ln().abs();
                }
                let key = (e, i);
                if next.get(&key).is_none_or(|x| sc > x.0) {
                    next.insert(key, (sc, j));
                }
            }
        }
        if next.is_empty() {
            return None;
        }
        back.push(next.iter().map(|(k, v)| (*k, v.1)).collect());
        dp = next;
    }
    // Walk back from the best end state.
    let (&(mut e, mut i), _) = dp.iter().max_by(|a, b| a.1 .0.partial_cmp(&b.1 .0).unwrap())?;
    let mut ends = vec![e];
    for s in (1..n).rev() {
        let j = back[s][&(e, i)];
        ends.push(i);
        e = i;
        i = j;
    }
    ends.reverse(); // ends[k] = end point of segment k; segment k starts at ends[k-1]
    let mut starts = vec![pos[0] as f64 * WIN];
    for k in 0..n - 1 {
        starts.push(pos[ends[k]] as f64 * WIN);
    }
    Some(starts)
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

    /// Run with AZAN_FILES=a.wav,b.mp3 cargo test --lib detect_files -- --nocapture --ignored
    #[test]
    #[ignore]
    fn detect_files() {
        for f in std::env::var("AZAN_FILES").unwrap_or_default().split(',').filter(|s| !s.is_empty()) {
            let env = Decoder::new(BufReader::new(File::open(f).unwrap())).map(envelope).unwrap();
            let r: Vec<String> = detect(&env, LINES).unwrap_or_default().iter().map(|v| format!("{v:.1}")).collect();
            let old: Vec<String> = fit(segments(&env), LINES, env.len() as f64 * WIN).iter().map(|v| format!("{v:.1}")).collect();
            println!("{f}\n  new: {}\n  old: {}", r.join(" "), old.join(" "));
        }
    }

    #[test]
    fn fit_merges_and_splits() {
        let segs = vec![(0.0, 1.0), (1.1, 2.0), (3.0, 4.0)];
        assert_eq!(fit(segs.clone(), 2, 4.0), vec![0.0, 3.0]);
        assert_eq!(fit(segs, 4, 4.0).len(), 4);
        assert_eq!(fit(vec![], 3, 9.0), vec![0.0, 3.0, 6.0]);
    }
}
