//! Azan playback on a dedicated thread (the audio output is not Send).
//! A fresh output stream is opened for each azan so a changed default
//! device (headphones, monitor speakers) is picked up.
use rodio::{Decoder, OutputStream, Sink};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

enum Cmd {
    Play(PathBuf, f32),
    Stop,
    Volume(f32),
}

pub struct Audio {
    tx: Mutex<Sender<Cmd>>,
    playing: Arc<AtomicBool>,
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
        }
    }

    fn send(&self, cmd: Cmd) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(cmd);
        }
    }

    pub fn play(&self, path: PathBuf, volume: f32) {
        self.playing.store(true, Ordering::SeqCst);
        self.send(Cmd::Play(path, volume));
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
}

fn audio_loop(rx: Receiver<Cmd>, playing: Arc<AtomicBool>) {
    let mut current: Option<(OutputStream, Sink)> = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(300)) {
            Ok(Cmd::Play(path, vol)) => {
                current = None;
                match open(&path, vol) {
                    Ok(pair) => current = Some(pair),
                    Err(e) => eprintln!("audio: {e}"),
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

fn open(path: &PathBuf, vol: f32) -> Result<(OutputStream, Sink), String> {
    let (stream, handle) = OutputStream::try_default().map_err(|e| e.to_string())?;
    let sink = Sink::try_new(&handle).map_err(|e| e.to_string())?;
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let source = Decoder::new(BufReader::new(file)).map_err(|e| e.to_string())?;
    sink.set_volume(vol.clamp(0.0, 1.0));
    sink.append(source);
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
