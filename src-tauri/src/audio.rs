//! Azan playback on a dedicated thread (the audio output is not Send).
//! A fresh output stream is opened for each azan so a changed default
//! device (headphones, monitor speakers) is picked up.
use rodio::{Decoder, OutputStream, Sink, Source};
use std::fs::File;
use std::io::{BufReader, Cursor};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};

/// The default azan is compiled into the app, so it can't go missing from the install folder.
pub static BUNDLED: &[u8] = include_bytes!("../resources/adhan.mp3");
use std::time::{Duration, Instant};

type Reply = Sender<Result<(), String>>;

enum Cmd {
    /// None = the bundled azan.
    Play(Option<PathBuf>, f32, Option<Reply>),
    /// The reason is written to the log.
    Stop(&'static str),
    Volume(f32),
}

/// Writes a line to the app's log file.
pub type Log = Box<dyn Fn(&str) + Send + 'static>;

pub struct Audio {
    tx: Mutex<Sender<Cmd>>,
    playing: Arc<AtomicBool>,
    /// When the current azan started, for highlighting the words.
    started: Mutex<Option<Instant>>,
}

impl Audio {
    pub fn start(log: Log) -> Self {
        let (tx, rx) = channel();
        let playing = Arc::new(AtomicBool::new(false));
        let flag = playing.clone();
        std::thread::Builder::new()
            .name("azan-audio".into())
            .spawn(move || audio_loop(rx, flag, log))
            .expect("audio thread");
        Audio {
            tx: Mutex::new(tx),
            playing,
            started: Mutex::new(None),
        }
    }

    fn send(&self, cmd: Cmd) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(cmd);
        }
    }

    /// Starts the azan and returns whether it actually started (waits up to 3 s).
    pub fn play(&self, path: Option<PathBuf>, volume: f32) -> Result<(), String> {
        self.playing.store(true, Ordering::SeqCst);
        let (tx, rx) = channel();
        self.send(Cmd::Play(path, volume, Some(tx)));
        let res = match rx.recv_timeout(Duration::from_secs(3)) {
            Ok(r) => r,
            Err(_) => Err("The sound device did not respond".into()),
        };
        *self.started.lock().unwrap() = res.is_ok().then(Instant::now);
        res
    }

    pub fn stop(&self, reason: &'static str) {
        self.send(Cmd::Stop(reason));
    }

    pub fn set_volume(&self, v: f32) {
        self.send(Cmd::Volume(v));
    }

    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::SeqCst)
    }

    /// Seconds since the current azan started, while it is playing.
    pub fn elapsed(&self) -> Option<f64> {
        if !self.is_playing() {
            return None;
        }
        self.started.lock().unwrap().map(|t| t.elapsed().as_secs_f64())
    }
}

/// What is playing now.
struct Current {
    stream: OutputStream,
    sink: Sink,
    path: Option<PathBuf>,
    vol: f32,
    started: Instant,
    /// Length of the recording, if the file says.
    length: Option<Duration>,
    /// Last playback position seen moving, and when.
    last_pos: Duration,
    last_move: Instant,
}

fn secs(d: Duration) -> String {
    format!("{:.0}s", d.as_secs_f64())
}

fn audio_loop(rx: Receiver<Cmd>, playing: Arc<AtomicBool>, log: Log) {
    let mut current: Option<Current> = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(300)) {
            Ok(Cmd::Play(path, vol, reply)) => {
                if let Some(c) = current.take() {
                    log(&format!("azan restarted after {}", secs(c.sink.get_pos())));
                }
                // A custom file that fails falls back to the bundled azan.
                let res = match &path {
                    Some(p) => open(Some(p), vol).map(|o| (o, path.clone())).or_else(|e| {
                        log(&format!("{e}; using the bundled azan"));
                        open(None, vol).map(|o| (o, None))
                    }),
                    None => open(None, vol).map(|o| (o, None)),
                };
                let res = res.map(|((stream, sink, length), path)| {
                    current = Some(Current {
                        stream,
                        sink,
                        path,
                        vol,
                        started: Instant::now(),
                        length,
                        last_pos: Duration::ZERO,
                        last_move: Instant::now(),
                    })
                });
                if let Err(e) = &res {
                    log(&format!("audio: {e}"));
                }
                if let Some(r) = reply {
                    let _ = r.send(res);
                }
            }
            Ok(Cmd::Stop(reason)) => {
                if let Some(c) = current.take() {
                    log(&format!("azan stopped after {} ({reason})", secs(c.sink.get_pos())));
                }
            }
            Ok(Cmd::Volume(v)) => {
                if let Some(c) = &mut current {
                    c.vol = v.clamp(0.0, 1.0);
                    c.sink.set_volume(c.vol);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if let Some(c) = &mut current {
            if c.sink.empty() {
                let len = c.length.map(|l| format!(" of {}", secs(l))).unwrap_or_default();
                log(&format!(
                    "azan finished: played {}{len} in {}",
                    secs(c.sink.get_pos()),
                    secs(c.started.elapsed())
                ));
                current = None;
            } else {
                let pos = c.sink.get_pos();
                if pos > c.last_pos {
                    c.last_pos = pos;
                    c.last_move = Instant::now();
                } else if c.last_move.elapsed() > Duration::from_secs(3) {
                    // The sound device went away or stalled (sleep, headphones,
                    // monitor speakers): reopen on the current default device
                    // and carry on from the same place.
                    log(&format!("sound output stalled at {}; reopening", secs(pos)));
                    match open(c.path.as_ref(), c.vol) {
                        Ok((stream, sink, _)) => {
                            let _ = sink.try_seek(pos);
                            c.stream = stream;
                            c.sink = sink;
                        }
                        Err(e) => log(&format!("could not reopen sound output: {e}")),
                    }
                    c.last_move = Instant::now();
                }
            }
        }
        playing.store(current.is_some(), Ordering::SeqCst);
    }
}

fn open(path: Option<&PathBuf>, vol: f32) -> Result<(OutputStream, Sink, Option<Duration>), String> {
    let (stream, handle) =
        OutputStream::try_default().map_err(|e| format!("No sound output device: {e}"))?;
    let sink = Sink::try_new(&handle).map_err(|e| format!("Sound output error: {e}"))?;
    let length;
    match path {
        Some(p) => {
            let file = File::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
            let d = Decoder::new(BufReader::new(file)).map_err(|e| e.to_string())?;
            length = d.total_duration();
            sink.append(d);
        }
        None => {
            let d = Decoder::new(Cursor::new(BUNDLED)).map_err(|e| e.to_string())?;
            length = d.total_duration();
            sink.append(d);
        }
    }
    sink.set_volume(vol.clamp(0.0, 1.0));
    sink.play();
    Ok((stream, sink, length))
}

/// Shortest recording accepted as a full azan.
pub const MIN_AZAN_SECS: f64 = 60.0;

/// Length of a recording in seconds, by decoding it (works when the file has no length header).
pub fn length_secs(path: &PathBuf) -> Option<f64> {
    let d = Decoder::new(BufReader::new(File::open(path).ok()?)).ok()?;
    let (rate, ch) = (d.sample_rate() as f64, d.channels() as f64);
    Some(d.count() as f64 / rate / ch)
}

/// Checks that a file can be decoded as audio.
pub fn validate(path: &PathBuf) -> Result<(), String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    Decoder::new(BufReader::new(file))
        .map(|_| ())
        .map_err(|_| "This file could not be read as audio. Please choose an MP3 file.".to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn bundled_azan_decodes() {
        let d = rodio::Decoder::new(std::io::Cursor::new(super::BUNDLED)).unwrap();
        let n = d.take(44100 * 2).count();
        assert!(n > 40000, "decoded {n} samples");
    }
}

