//! Sound playback on one chosen output, in a dedicated thread (rodio streams are not Send).
//!
//! Sleeps completely (`0 %` CPU) when idle, and closes the Windows audio stream after a few
//! seconds of silence so no background mixer resources remain allocated.
//!
//! Lecture de sons sur une sortie choisie, dans un fil dédié (les flux rodio ne sont pas `Send`).
//!
//! Dort complètement (`0 %` de CPU) au repos et ferme le flux audio système après quelques
//! secondes de silence afin de ne conserver aucune ressource de mixage en arrière-plan.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};

/// Keys whose sound is currently playing (read by the daemon / UI).
///
/// Touches dont le son est en cours de lecture (lu par le démon et l'interface).
pub type Playing = Arc<Mutex<HashSet<u8>>>;

pub enum SoundCmd {
    /// None = Windows default output.
    ///
    /// `None` = sortie par défaut du système.
    SetOutput(Option<String>),
    /// `looping`: repeat until the same key is pressed again (a second press stops it).
    ///
    /// `looping` : répète le son jusqu'à un nouvel appui sur la même touche (le second appui l'arrête).
    Play { key: u8, path: PathBuf, volume: f32, restart: bool, looping: bool, stop_others: bool },
    StopAll,
}

#[derive(Clone)]
pub struct SoundPlayer {
    tx: Sender<SoundCmd>,
}

impl SoundPlayer {
    pub fn start(
        errors: Sender<String>,
        playing: Playing,
        on_change: impl Fn() + Send + 'static,
    ) -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        std::thread::Builder::new()
            .name("deck-sound".into())
            .spawn(move || run(rx, errors, playing, Box::new(on_change)))
            .expect("sound thread");
        Self { tx }
    }

    pub fn send(&self, cmd: SoundCmd) {
        let _ = self.tx.send(cmd);
    }
}

struct Output {
    /// Device id this sink was opened for (None = default at that time).
    ///
    /// Identifiant du périphérique pour lequel ce flux a été ouvert (`None` = sortie par défaut à ce moment-là).
    wanted: Option<String>,
    opened_id: Option<String>,
    sink: MixerDeviceSink,
}

fn device_id(d: &rodio::cpal::Device) -> Option<String> {
    d.id().ok().map(|i| i.id().to_string())
}

fn open(wanted: &Option<String>) -> Result<Output, String> {
    let host = rodio::cpal::default_host();
    let device = match wanted {
        Some(id) => host
            .output_devices()
            .map_err(|e| e.to_string())?
            .find(|d| device_id(d).as_deref() == Some(id.as_str()))
            .ok_or_else(|| {
                tr!("sortie audio choisie introuvable (débranchée ?)", "chosen audio output not found (unplugged?)")
                    .to_string()
            })?,
        None => host
            .default_output_device()
            .ok_or(tr!("aucune sortie audio par défaut", "no default audio output"))?,
    };
    let opened_id = device_id(&device);
    let mut sink = DeviceSinkBuilder::from_device(device)
        .and_then(|b| b.open_stream())
        .map_err(|e| trf!("ouverture de la sortie audio : {e}", "opening the audio output: {e}"))?;
    sink.log_on_drop(false);
    Ok(Output { wanted: wanted.clone(), opened_id, sink })
}

/// Close the output sink after this much idle silence to free WASAPI buffers.
///
/// Ferme le flux de sortie après cette durée de silence au repos pour libérer les tampons audio.
const IDLE_CLOSE: Duration = Duration::from_secs(8);

fn run(
    rx: Receiver<SoundCmd>,
    errors: Sender<String>,
    shared: Playing,
    on_change: Box<dyn Fn() + Send>,
) {
    crate::audio::com_init();
    let mut wanted: Option<String> = None;
    let mut out: Option<Output> = None;
    let mut playing: HashMap<u8, Vec<Player>> = HashMap::new();
    let mut published: HashSet<u8> = HashSet::new();

    loop {
        playing.retain(|_, list| {
            list.retain(|p| !p.empty());
            !list.is_empty()
        });
        let now_set: HashSet<u8> = playing.keys().copied().collect();
        if now_set != published {
            published = now_set.clone();
            *shared.lock().unwrap() = now_set;
            on_change();
        }

        let cmd = if !playing.is_empty() {
            match rx.recv_timeout(Duration::from_millis(150)) {
                Ok(c) => c,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else if out.is_some() {
            match rx.recv_timeout(IDLE_CLOSE) {
                Ok(c) => c,
                Err(RecvTimeoutError::Timeout) => {
                    out = None; // release audio stream and mixer thread / libère le flux audio et le fil du mixeur
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            // Completely idle: block indefinitely with 0% CPU / Complètement inactif : bloque indéfiniment à 0 % de CPU.
            match rx.recv() {
                Ok(c) => c,
                Err(_) => break,
            }
        };

        match cmd {
            SoundCmd::SetOutput(id) => {
                if id != wanted {
                    wanted = id;
                    playing.clear();
                    out = None;
                }
            }
            SoundCmd::StopAll => playing.clear(),
            SoundCmd::Play { key, path, volume, restart, looping, stop_others } => {
                if looping && playing.get(&key).is_some_and(|l| l.iter().any(|p| !p.empty())) {
                    playing.remove(&key);
                    continue;
                }
                if stop_others {
                    playing.retain(|k, _| *k == key);
                }
                let stale = match &out {
                    None => true,
                    Some(o) => {
                        o.wanted != wanted
                            || (wanted.is_none()
                                && rodio::cpal::default_host()
                                    .default_output_device()
                                    .and_then(|d| device_id(&d))
                                    != o.opened_id)
                    }
                };
                if stale {
                    playing.clear();
                    out = None;
                    match open(&wanted) {
                        Ok(o) => out = Some(o),
                        Err(e) => {
                            let _ = errors.send(e);
                            continue;
                        }
                    }
                }
                let Some(o) = &out else { continue };
                let file = match File::open(&path) {
                    Ok(f) => f,
                    Err(e) => {
                        let _ = errors.send(format!("{} : {e}", path.display()));
                        continue;
                    }
                };
                let source = match Decoder::new(BufReader::new(file)) {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = errors.send(trf!(
                            "{} : format non lu ({e})",
                            "{}: unreadable format ({e})",
                            path.display()
                        ));
                        continue;
                    }
                };
                let list = playing.entry(key).or_default();
                list.retain(|p| !p.empty());
                if restart {
                    list.clear();
                }
                let player = Player::connect_new(o.sink.mixer());
                player.set_volume(volume);
                if looping {
                    player.append(source.buffered().repeat_infinite());
                } else {
                    player.append(source);
                }
                list.push(player);
            }
        }
    }
}
