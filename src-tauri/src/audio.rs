//! Azan playback on a dedicated thread (the audio output is not Send).
//! A fresh output stream is opened for each azan so a changed default
//! device (headphones, monitor speakers) is picked up.
use rodio::{Decoder, OutputStream, Sink};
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
    Stop,
    Volume(f32),
}

pub struct Audio {
    tx: Mutex<Sender<Cmd>>,
    playing: Arc<AtomicBool>,
    /// When the current azan started, for highlighting the words.
    started: Mutex<Option<Instant>>,
}

impl Audio {
    pub fn start() -> Self {
        let (tx, rx) = channel();
        let playing = Arc::new(AtomicBool::new(false));
        let flag = playing.clone();
        std::thread::Builder::new()
            .name("azan-audio".into())
            .spawn(move || audio_loop(rx, flag))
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

    pub fn stop(&self) {
        self.send(Cmd::Stop);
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

fn audio_loop(rx: Receiver<Cmd>, playing: Arc<AtomicBool>) {
    let mut current: Option<(OutputStream, Sink)> = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(300)) {
            Ok(Cmd::Play(path, vol, reply)) => {
                current = None;
                // A custom file that fails falls back to the bundled azan.
                let res = match &path {
                    Some(p) => open(Some(p), vol).or_else(|e| {
                        eprintln!("audio: {e}; using bundled azan");
                        open(None, vol)
                    }),
                    None => open(None, vol),
                };
                let res = res.map(|pair| current = Some(pair));
                if let Err(e) = &res {
                    eprintln!("audio: {e}");
                }
                if let Some(r) = reply {
                    let _ = r.send(res);
                }
            }
            Ok(Cmd::Stop) => current = None,
            Ok(Cmd::Volume(v)) => {
                if let Some((_, sink)) = &current {
                    sink.set_volume(v.clamp(0.0, 1.0));
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if current.as_ref().map(|(_, s)| s.empty()).unwrap_or(true) {
            current = None;
        }
        playing.store(current.is_some(), Ordering::SeqCst);
    }
}

fn open(path: Option<&PathBuf>, vol: f32) -> Result<(OutputStream, Sink), String> {
    let (stream, handle) =
        OutputStream::try_default().map_err(|e| format!("No sound output device: {e}"))?;
    let sink = Sink::try_new(&handle).map_err(|e| format!("Sound output error: {e}"))?;
    match path {
        Some(p) => {
            let file = File::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
            sink.append(Decoder::new(BufReader::new(file)).map_err(|e| e.to_string())?);
        }
        None => sink.append(Decoder::new(Cursor::new(BUNDLED)).map_err(|e| e.to_string())?),
    }
    sink.set_volume(vol.clamp(0.0, 1.0));
    sink.play();
    Ok((stream, sink))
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
