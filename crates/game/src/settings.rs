//! What the player chose on the options page, kept beside the saves so the game starts as it was left.

use crate::store;
use std::fs;
use std::path::Path;

const FILE: &str = "settings.txt";
/// Written by older versions while the sound was off.
const OLD_MUTED: &str = "muted";
/// Longer lines are nobody's settings.
const LONGEST: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub style: String,
    pub muted: bool,
    pub full_screen: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { style: "classic".into(), muted: false, full_screen: false }
    }
}

impl Settings {
    /// Takes what it understands and leaves the rest at its default, so a damaged file never stops the game.
    /// Whether the style exists is for the library to say.
    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for line in text.lines().filter(|line| line.len() <= LONGEST) {
            let Some((key, value)) = line.trim().split_once(' ') else { continue };
            let value = value.trim();
            let switch = match value {
                "on" => Some(true),
                "off" => Some(false),
                _ => None,
            };
            match (key, switch) {
                ("style", _) if is_name(value) => settings.style = value.into(),
                ("sound", Some(on)) => settings.muted = !on,
                ("full_screen", Some(on)) => settings.full_screen = on,
                _ => {}
            }
        }
        settings
    }

    pub fn to_text(&self) -> String {
        let switch = |on: bool| if on { "on" } else { "off" };
        format!(
            "version 1\nstyle {}\nsound {}\nfull_screen {}\n",
            self.style,
            switch(!self.muted),
            switch(self.full_screen)
        )
    }

    pub fn load() -> Self {
        store::default_folder().map_or_else(Self::default, |folder| Self::load_from(&folder))
    }

    pub fn load_from(folder: &Path) -> Self {
        match fs::read_to_string(folder.join(FILE)) {
            Ok(text) => Self::parse(&text),
            Err(_) => Self { muted: folder.join(OLD_MUTED).exists(), ..Self::default() },
        }
    }

    /// Not worth a message when it fails: the game plays the same, it only forgets.
    pub fn save(&self) {
        if let Some(folder) = store::default_folder() {
            self.save_to(&folder);
        }
    }

    pub fn save_to(&self, folder: &Path) {
        let written = fs::create_dir_all(folder).and_then(|()| fs::write(folder.join(FILE), self.to_text()));
        if written.is_ok() {
            let _ = fs::remove_file(folder.join(OLD_MUTED));
        }
    }
}

/// Style names are file names without their ending.
fn is_name(text: &str) -> bool {
    (1..=40).contains(&text.len()) && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_come_back_as_they_were_written() {
        let chosen = Settings { style: "night".into(), muted: true, full_screen: true };
        assert_eq!(Settings::parse(&chosen.to_text()), chosen);
    }

    #[test]
    fn a_damaged_file_keeps_what_can_be_read() {
        let text = "sound off\nstyle ../../etc/passwd\nfull_screen maybe\nzoom 3\n\0\u{1F600}\nstyle";
        assert_eq!(Settings::parse(text), Settings { muted: true, ..Settings::default() });
        assert_eq!(Settings::parse(&"x".repeat(10_000)), Settings::default());
    }

    #[test]
    fn the_old_file_for_sound_is_read_once_and_replaced() {
        let folder = std::env::temp_dir().join(format!("omarcity-settings-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(OLD_MUTED), "").unwrap();
        let settings = Settings::load_from(&folder);
        assert!(settings.muted);
        settings.save_to(&folder);
        assert!(!folder.join(OLD_MUTED).exists());
        assert_eq!(Settings::load_from(&folder), settings);
        fs::remove_dir_all(&folder).unwrap();
    }
}
