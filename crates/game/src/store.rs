//! The player's cities on disk. Every `city*.txt` in the folder is one of them, whatever region it
//! lies in: deleting the folder is all it takes to start afresh.

use omarcity_sim::{City, MOST_REGIONS, NEIGHBOURS, REGION, town_name};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use std::{env, fs};

pub type Plot = (i32, i32);

pub struct Site {
    pub path: PathBuf,
    pub plot: Plot,
    pub city: City,
    saved: SystemTime,
}

impl Site {
    pub fn region(&self) -> u32 {
        self.city.region()
    }
}

/// All cities of every region, except the one being played.
#[derive(Default)]
pub struct Regions {
    folder: Option<PathBuf>,
    pub sites: Vec<Site>,
    /// Files that could not be read. They are left alone.
    pub problems: Vec<String>,
}

pub fn default_folder() -> Option<PathBuf> {
    let data = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))?;
    Some(data.join("omarcity"))
}

/// Writes next to the old save and swaps them, so a crash never leaves half a city.
pub fn save(path: &Path, city: &City) -> Result<(), String> {
    let half_done = path.with_extension("tmp");
    fs::create_dir_all(path.parent().unwrap_or(path))
        .and_then(|()| fs::write(&half_done, city.to_text()))
        .and_then(|()| fs::rename(&half_done, path))
        .map_err(|e| format!("could not save: {e}"))
}

/// Every place in the region, the middle first.
fn plots() -> Vec<Plot> {
    let mut all: Vec<Plot> = (0..REGION).flat_map(|y| (0..REGION).map(move |x| (x, y))).collect();
    all.sort_by_key(|(x, y)| (x - REGION / 2).abs() + (y - REGION / 2).abs());
    all
}

impl Regions {
    pub fn load(folder: PathBuf) -> Self {
        let mut region = Self { folder: Some(folder.clone()), ..Self::default() };
        let mut found = Vec::new();
        for path in fs::read_dir(&folder).into_iter().flatten().flatten().map(|entry| entry.path()) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if !name.starts_with("city") || !name.ends_with(".txt") {
                continue;
            }
            let text = fs::read_to_string(&path).map_err(|e| e.to_string());
            match text.and_then(|text| City::from_text(&text)) {
                Ok(city) => {
                    let saved =
                        fs::metadata(&path).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
                    found.push((path, city, saved));
                }
                Err(e) => region.problems.push(format!("{}: {e}", path.display())),
            }
        }
        // Cities that know their place come first. The others get what is left, always in the
        // same order, so they do not move around before they are saved again.
        found.sort_by_key(|(path, city, _)| (city.plot().is_none(), path.as_os_str().len(), path.clone()));
        for (path, mut city, saved) in found {
            let wish = city.plot().filter(|plot| region.at(city.region(), *plot).is_none());
            let Some(plot) = wish.or_else(|| region.free_plot(city.region())) else {
                region.problems.push(format!("{}: there is no room left in the region", path.display()));
                continue;
            };
            city.settle(plot);
            region.sites.push(Site { path, plot, city, saved });
        }
        region
    }

    pub fn at(&self, region: u32, plot: Plot) -> Option<&City> {
        self.sites.iter().find(|s| s.region() == region && s.plot == plot).map(|s| &s.city)
    }

    /// The free place closest to the middle.
    pub fn free_plot(&self, region: u32) -> Option<Plot> {
        plots().into_iter().find(|plot| self.at(region, *plot).is_none())
    }

    /// Regions with a city in them, in order.
    pub fn numbers(&self) -> Vec<u32> {
        let mut numbers: Vec<u32> = self.sites.iter().map(Site::region).collect();
        numbers.sort_unstable();
        numbers.dedup();
        numbers
    }

    /// The first region without a city, for a fresh map.
    pub fn fresh(&self) -> Option<u32> {
        (1..=MOST_REGIONS).find(|n| self.sites.iter().all(|s| s.region() != *n))
    }

    /// A free place beside the city played last, or else the free place closest to the middle of its region.
    pub fn next_door(&self) -> Option<(u32, Plot)> {
        let last = self.latest()?;
        let region = last.region();
        let (x, y) = last.plot;
        let beside = NEIGHBOURS.iter().map(|(_, dx, dy)| (x + dx, y + dy));
        let inside = |p: &Plot| (0..REGION).contains(&p.0) && (0..REGION).contains(&p.1);
        let free = beside.filter(inside).find(|p| self.at(region, *p).is_none());
        Some((region, free.or_else(|| self.free_plot(region))?))
    }

    pub fn take(&mut self, region: u32, plot: Plot) -> Option<Site> {
        let index = self.sites.iter().position(|s| s.region() == region && s.plot == plot)?;
        Some(self.sites.swap_remove(index))
    }

    /// The city that was played last.
    pub fn latest(&self) -> Option<&Site> {
        self.sites.iter().max_by_key(|s| s.saved)
    }

    pub fn take_latest(&mut self) -> Option<Site> {
        let latest = self.latest()?;
        let (region, plot) = (latest.region(), latest.plot);
        self.take(region, plot)
    }

    pub fn put_back(&mut self, path: PathBuf, plot: Plot, city: City) {
        self.sites.push(Site { path, plot, city, saved: SystemTime::now() });
    }

    /// A new city for a free place. Nothing is written until it is saved.
    pub fn found(&self, region: u32, plot: Plot, side: i32, seed: u32) -> (City, Option<PathBuf>) {
        let mut city = City::generate(side, side, seed);
        city.settle(plot);
        city.join(region);
        let taken = |name: &str| self.sites.iter().any(|s| s.city.name() == name);
        if let Some(name) = (0..100).map(|n| town_name(seed.wrapping_add(n))).find(|name| !taken(name)) {
            city.rename(&name);
        }
        (city, self.new_path())
    }

    fn new_path(&self) -> Option<PathBuf> {
        let folder = self.folder.as_ref()?;
        let names = std::iter::once("city.txt".to_string()).chain((2..).map(|n| format!("city-{n}.txt")));
        names.map(|name| folder.join(name)).find(|path| !path.exists())
    }

    /// Tells a city who lives around it.
    pub fn introduce(&self, city: &mut City) {
        let Some((x, y)) = city.plot() else { return };
        for (side, (_, dx, dy)) in NEIGHBOURS.iter().enumerate() {
            city.meet(side, self.at(city.region(), (x + dx, y + dy)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            Self(env::temp_dir().join(format!("omarcity-{name}-{}", std::process::id())))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn cities_are_founded_saved_and_found_again() {
        let folder = Folder::new("region");
        let mut names = Vec::new();
        for n in 0..REGION * REGION {
            let region = Regions::load(folder.0.clone());
            assert_eq!(region.sites.len(), n as usize);
            let plot = region.free_plot(1).unwrap();
            assert!(n > 0 || plot == (REGION / 2, REGION / 2));
            // The same seed each time, and still every name and file is new.
            let (city, path) = region.found(1, plot, 20, 9);
            assert!(!names.contains(&city.name().to_string()));
            names.push(city.name().into());
            save(&path.unwrap(), &city).unwrap();
        }
        let mut region = Regions::load(folder.0.clone());
        assert_eq!(region.free_plot(1), None);
        assert!(region.problems.is_empty());
        assert!(region.take_latest().is_some());
        assert_eq!(region.sites.len(), 8);
    }

    #[test]
    fn old_and_damaged_saves_are_kept_as_they_are() {
        let folder = Folder::new("old");
        let old = "omarcity 1\nsize 2 1\nrow ....\n";
        fs::create_dir_all(&folder.0).unwrap();
        for (name, text) in
            [("city.txt", old), ("city-17.txt", old), ("city-3.txt", "nonsense"), ("x.txt", "")]
        {
            fs::write(folder.0.join(name), text).unwrap();
        }
        let region = Regions::load(folder.0.clone());
        assert_eq!(region.at(1, (1, 1)).map(City::width), Some(2));
        assert_eq!((region.sites.len(), region.problems.len()), (2, 1));
        assert_eq!(region.sites[0].path, folder.0.join("city.txt"), "the first city gets the middle");
        assert_eq!(region.new_path(), Some(folder.0.join("city-2.txt")));
        assert_eq!(fs::read_to_string(folder.0.join("city-3.txt")).unwrap(), "nonsense");
    }

    #[test]
    fn a_fresh_map_has_a_region_of_its_own_and_next_door_is_beside_the_last_city() {
        let folder = Folder::new("regions");
        let mut regions = Regions::load(folder.0.clone());
        assert_eq!((regions.fresh(), regions.next_door()), (Some(1), None));
        let middle = (REGION / 2, REGION / 2);
        let (first, path) = regions.found(1, middle, 20, 1);
        save(&path.unwrap(), &first).unwrap();
        regions = Regions::load(folder.0.clone());
        assert_eq!(regions.fresh(), Some(2));
        let (region, plot) = regions.next_door().unwrap();
        assert_eq!(region, 1);
        assert_eq!((plot.0 - middle.0).abs() + (plot.1 - middle.1).abs(), 1, "beside it");

        let (mut fresh, path) = regions.found(2, middle, 20, 2);
        save(&path.unwrap(), &fresh).unwrap();
        regions = Regions::load(folder.0.clone());
        assert_eq!((regions.numbers(), regions.fresh()), (vec![1, 2], Some(3)));
        regions.introduce(&mut fresh);
        assert!((0..4).all(|side| fresh.neighbour(side).is_none()), "nobody lives beside a fresh city");
        assert!(regions.at(2, middle).is_some() && regions.at(1, middle).is_some());
        assert_eq!(regions.free_plot(2), regions.free_plot(1));
    }
}
