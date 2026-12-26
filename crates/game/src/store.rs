//! The player's city on disk.

use omarcity_sim::City;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs, io};

pub fn default_path() -> Option<PathBuf> {
    let data = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))?;
    Some(data.join("omarcity/city.txt"))
}

/// The saved city, or `None` if there is none yet.
pub fn load(path: &PathBuf) -> Result<Option<City>, String> {
    match fs::read_to_string(path) {
        Ok(text) => City::from_text(&text).map(Some).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Writes next to the old save and swaps them, so a crash never leaves half a city.
pub fn save(path: &PathBuf, city: &City) -> Result<(), String> {
    let half_done = path.with_extension("tmp");
    fs::create_dir_all(path.parent().unwrap_or(path))
        .and_then(|()| fs::write(&half_done, city.to_text()))
        .and_then(|()| fs::rename(&half_done, path))
        .map_err(|e| format!("could not save: {e}"))
}

/// Moves the current save aside, so starting over never destroys a city.
pub fn set_aside(path: &PathBuf) -> Result<Option<PathBuf>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut kept = path.with_file_name(format!("city-{now}.txt"));
    let mut n = 1;
    while kept.exists() {
        kept = path.with_file_name(format!("city-{now}-{n}.txt"));
        n += 1;
    }
    fs::rename(path, &kept).map_err(|e| format!("could not keep the old city: {e}"))?;
    Ok(Some(kept))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_load_and_old_cities_are_kept() {
        let folder = env::temp_dir().join(format!("omarcity-store-{}", std::process::id()));
        let path = folder.join("deeper/city.txt");
        assert!(load(&path).unwrap().is_none());
        assert!(set_aside(&path).unwrap().is_none());

        let city = City::generate(20, 20, 9);
        save(&path, &city).unwrap();
        assert_eq!(load(&path).unwrap().unwrap().to_text(), city.to_text());

        let first = set_aside(&path).unwrap().unwrap();
        save(&path, &city).unwrap();
        let second = set_aside(&path).unwrap().unwrap();
        assert!(first != second && first.exists() && second.exists() && !path.exists());

        fs::write(&path, "nonsense").unwrap();
        assert!(load(&path).is_err());
        fs::remove_dir_all(&folder).unwrap();
    }
}
