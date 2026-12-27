//! Plays the sounds. Without sound hardware the game simply stays silent.

use crate::store;
use omarcity_sound::{Background, Sound};
use raylib::core::audio::{Music, RaylibAudio, Sound as Loaded};
use std::fs;
use std::path::{Path, PathBuf};
use std::thread::{ScopedJoinHandle, scope};

/// The same sound again sooner than this would only be noise.
const PAUSE: f64 = 0.1;
/// Seconds until a background has reached a new loudness.
const BLEND: f32 = 0.8;

/// How loud each background is, from 0 to 1, in the order of `Background::ALL`.
pub type Surroundings = [f32; Background::ALL.len()];

struct Repeated<'a> {
    music: Music<'a>,
    loudness: f32,
    /// raylib reads from here as long as the music plays. Declared after it, so it goes last.
    _file: Vec<u8>,
}

pub struct Speaker<'a> {
    /// In the order of `Sound::ALL`, with the time each was last played.
    sounds: Vec<(Loaded<'a>, f64)>,
    backgrounds: Vec<Repeated<'a>>,
    turn: u32,
}

impl<'a> Speaker<'a> {
    pub fn new(audio: &'a RaylibAudio) -> Option<Self> {
        // Together, because the long ones take a moment.
        let (short, long) = scope(|s| {
            let short = Sound::ALL.map(|sound| s.spawn(move || sound.wav()));
            let long = Background::ALL.map(|background| s.spawn(move || background.wav()));
            let done = |worker: ScopedJoinHandle<Vec<u8>>| worker.join().expect("only calculates");
            (short.map(done), long.map(done))
        });
        let load = |file: Vec<u8>| {
            let wave = audio.new_wave_from_memory(".wav", &file).ok()?;
            Some((audio.new_sound_from_wave(&wave).ok()?, f64::MIN))
        };
        let repeat = |file: Vec<u8>| {
            let mut music = audio.new_music_from_memory(".wav", &file).ok()?;
            music.set_looping(true);
            music.set_volume(0.0);
            music.play_stream();
            Some(Repeated { music, loudness: 0.0, _file: file })
        };
        let sounds = short.into_iter().map(load).collect::<Option<_>>()?;
        let backgrounds = long.into_iter().map(repeat).collect::<Option<_>>()?;
        Some(Self { sounds, backgrounds, turn: 0 })
    }

    /// Has to be called on every frame, or the backgrounds stop.
    pub fn surround(&mut self, wanted: Surroundings, seconds: f32) {
        for (background, wanted) in self.backgrounds.iter_mut().zip(wanted) {
            background.loudness += (wanted - background.loudness) * (seconds / BLEND).min(1.0);
            background.music.set_volume(background.loudness);
            background.music.update_stream();
        }
    }

    pub fn play(&mut self, sound: Sound, now: f64) {
        let (loaded, last) = &mut self.sounds[sound as usize];
        if now - *last < PAUSE {
            return;
        }
        *last = now;
        // Work never sounds exactly the same twice. Signals do, so they are recognised.
        let is_work = matches!(
            sound,
            Sound::Road | Sound::Zone | Sound::Build | Sound::Bulldoze | Sound::Land | Sound::Trees
        );
        self.turn = (self.turn + 1) % 5;
        loaded.set_pitch(if is_work { 0.92 + 0.04 * self.turn as f32 } else { 1.0 });
        loaded.play();
    }

    pub fn silence(&self) {
        self.sounds.iter().for_each(|(sound, _)| sound.stop());
    }
}

/// An empty file that is there while the sound is off, so the game starts as it was left.
fn muted_file() -> Option<PathBuf> {
    store::default_folder().map(|folder| folder.join("muted"))
}

pub fn was_muted() -> bool {
    muted_file().is_some_and(|file| file.exists())
}

/// Not worth a message when it fails: the sound is off or on all the same.
pub fn remember_muted(muted: bool) {
    let Some(file) = muted_file() else { return };
    let _ = match (muted, file.parent()) {
        (true, Some(folder)) => fs::create_dir_all(folder).and_then(|()| fs::write(&file, "")),
        _ => fs::remove_file(&file),
    };
}

/// Writes every sound as a file, to listen to them side by side.
pub fn write_all(folder: &Path) -> Result<(), String> {
    let sounds = Sound::ALL.map(|sound| (format!("{sound:?}"), sound.wav()));
    let backgrounds = Background::ALL.map(|b| (format!("background_{b:?}"), b.wav()));
    let write = |(name, file): (String, Vec<u8>)| fs::write(folder.join(name.to_lowercase() + ".wav"), file);
    fs::create_dir_all(folder)
        .and_then(|()| sounds.into_iter().chain(backgrounds).try_for_each(write))
        .map_err(|why| format!("cannot write to {}: {why}", folder.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs sound hardware, but plays nothing"]
    fn the_sound_card_takes_every_sound() {
        let audio = RaylibAudio::init_audio_device().expect("sound hardware");
        let started = std::time::Instant::now();
        let mut speaker = Speaker::new(&audio).expect("every sound can be loaded");
        println!("ready after {:?}", started.elapsed());
        // Silently, but through all of raylib.
        (0..20).for_each(|_| speaker.surround([0.0; Background::ALL.len()], 0.05));
        assert!(speaker.backgrounds.iter().all(|b| b.music.is_stream_playing()));
        assert_eq!(speaker.sounds.len(), Sound::ALL.len());
        for (sound, (loaded, _)) in Sound::ALL.iter().zip(&speaker.sounds) {
            assert!(loaded.is_sound_valid(), "{sound:?}");
        }
    }
}
