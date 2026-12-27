//! Plays the sounds. Without sound hardware the game simply stays silent.

use crate::store;
use omarcity_sound::Sound;
use raylib::core::audio::{RaylibAudio, Sound as Loaded};
use std::fs;
use std::path::{Path, PathBuf};

/// The same sound again sooner than this would only be noise.
const PAUSE: f64 = 0.1;

pub struct Speaker<'a> {
    /// In the order of `Sound::ALL`, with the time each was last played.
    sounds: Vec<(Loaded<'a>, f64)>,
    turn: u32,
}

impl<'a> Speaker<'a> {
    pub fn new(audio: &'a RaylibAudio) -> Option<Self> {
        let load = |sound: Sound| {
            let wave = audio.new_wave_from_memory(".wav", &sound.wav()).ok()?;
            Some((audio.new_sound_from_wave(&wave).ok()?, f64::MIN))
        };
        let sounds = Sound::ALL.into_iter().map(load).collect::<Option<_>>()?;
        Some(Self { sounds, turn: 0 })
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
    let write = |sound: Sound| fs::write(folder.join(format!("{sound:?}.wav").to_lowercase()), sound.wav());
    fs::create_dir_all(folder)
        .and_then(|()| Sound::ALL.into_iter().try_for_each(write))
        .map_err(|why| format!("cannot write to {}: {why}", folder.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs sound hardware, but plays nothing"]
    fn the_sound_card_takes_every_sound() {
        let audio = RaylibAudio::init_audio_device().expect("sound hardware");
        let speaker = Speaker::new(&audio).expect("every sound can be loaded");
        assert_eq!(speaker.sounds.len(), Sound::ALL.len());
        for (sound, (loaded, _)) in Sound::ALL.iter().zip(&speaker.sounds) {
            assert!(loaded.is_sound_valid(), "{sound:?}");
        }
    }
}
