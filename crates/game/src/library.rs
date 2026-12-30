//! Every recipe and style the game knows, built-in and from the player, reloaded when files change.

use omarcity_art::{LandmarkKind, Recipe, ServiceKind, Style, Zone};
use omarcity_sim::{Design, Facing, Landmark, Service, Use};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use std::{env, fs};

/// The same side for the art, which knows nothing of the city. Both list the sides in the same order.
pub fn art_facing(facing: Facing) -> omarcity_art::Facing {
    omarcity_art::Facing::ALL[facing as usize]
}

mod built_in {
    include!(concat!(env!("OUT_DIR"), "/built_in.rs"));
}

/// No sensible recipe or style comes near this.
const LARGEST_FILE: u64 = 256 * 1024;

type Stamp = BTreeMap<PathBuf, (Option<SystemTime>, u64)>;

pub struct Library {
    /// By file name without `.toml`. A player's file replaces a built-in one of the same name.
    pub recipes: BTreeMap<String, Recipe>,
    pub styles: BTreeMap<String, Style>,
    /// What is wrong with files that could not be used.
    pub problems: Vec<String>,
    stamp: Stamp,
    /// Folders holding `buildings/` and `styles/`, later ones winning.
    roots: Vec<PathBuf>,
}

impl Library {
    pub fn load() -> Self {
        Self::from(roots())
    }

    /// Only what comes with the game.
    pub fn built_in() -> Self {
        Self::from(Vec::new())
    }

    fn from(roots: Vec<PathBuf>) -> Self {
        // Stamped before reading, so a change made while reading is noticed next time.
        let stamp = stamp(&roots);
        let mut problems = Vec::new();
        let recipes = gather("buildings", &roots, built_in::BUILDINGS, Recipe::parse, &mut problems);
        let styles = gather("styles", &roots, built_in::STYLES, Style::parse, &mut problems);
        Self { recipes, styles, problems, stamp, roots }
    }

    /// Loads everything again if any file was added, changed or removed.
    pub fn refresh(&mut self) -> bool {
        let changed = stamp(&self.roots) != self.stamp;
        if changed {
            *self = Self::from(std::mem::take(&mut self.roots));
        }
        changed
    }

    /// What each recipe means to the city. Looks decide the density, so a recipe cannot claim to
    /// be a cottage that houses thousands. Always judged in the same style, so that switching
    /// styles never changes a city.
    pub fn designs(&self) -> Vec<Design> {
        let style = &self.styles["classic"];
        let design = |(key, recipe): (&String, &Recipe)| Design {
            recipe: key.clone(),
            purpose: match recipe.zone {
                Zone::Residential => Use::Residential,
                Zone::Commercial => Use::Commercial,
                Zone::Industrial => Use::Industrial,
                Zone::Civic if recipe.landmark.is_some() => {
                    Use::Landmark(landmark(recipe.landmark.expect("checked just now")))
                }
                Zone::Civic => match recipe.service {
                    None => Use::Civic,
                    Some(ServiceKind::Fire) => Use::Service(Service::Fire),
                    Some(ServiceKind::Police) => Use::Service(Service::Police),
                    Some(ServiceKind::School) => Use::Service(Service::School),
                    Some(ServiceKind::Hospital) => Use::Service(Service::Hospital),
                    Some(ServiceKind::Government) => Use::Government,
                    Some(ServiceKind::Culture) => Use::Culture,
                },
            },
            size: (recipe.size[0], recipe.size[1]),
            level: match recipe.height(style) {
                h if h < 42.0 => 1,
                h if h < 100.0 => 2,
                _ => 3,
            },
            front: Facing::ALL[recipe.front() as usize],
        };
        self.recipes.iter().map(design).collect()
    }

    /// Recipe keys in menu order: by zone, services first, then by lot size, then by name.
    pub fn menu(&self) -> Vec<String> {
        let mut keys: Vec<&String> = self.recipes.keys().collect();
        keys.sort_by_key(|k| {
            let r = &self.recipes[*k];
            (r.zone, r.service.is_none(), r.service, r.landmark, r.size[0] * r.size[1], r.name.clone())
        });
        keys.into_iter().cloned().collect()
    }
}

fn landmark(kind: LandmarkKind) -> Landmark {
    match kind {
        LandmarkKind::Lighthouse => Landmark::Lighthouse,
        LandmarkKind::Observatory => Landmark::Observatory,
        LandmarkKind::PalmHouse => Landmark::PalmHouse,
        LandmarkKind::Opera => Landmark::Opera,
        LandmarkKind::TradeHall => Landmark::TradeHall,
        LandmarkKind::TvTower => Landmark::TvTower,
        LandmarkKind::Memorial => Landmark::Memorial,
    }
}

fn roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    // While developing, edits to the built-in files show up without a rebuild.
    if cfg!(debug_assertions) {
        roots.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    }
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| Path::new(&home).join(".config")));
    roots.extend(config.map(|c| c.join("omarcity")));
    roots
}

fn toml_files(kind: &str, roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for root in roots {
        let Ok(entries) = fs::read_dir(root.join(kind)) else { continue };
        let mut found: Vec<_> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|e| e == "toml"))
            .collect();
        found.sort();
        files.extend(found);
    }
    files
}

fn stamp(roots: &[PathBuf]) -> Stamp {
    ["buildings", "styles"]
        .into_iter()
        .flat_map(|kind| toml_files(kind, roots))
        .filter_map(|path| {
            let meta = fs::metadata(&path).ok()?;
            Some((path, (meta.modified().ok(), meta.len())))
        })
        .collect()
}

fn gather<T>(
    kind: &str,
    roots: &[PathBuf],
    built_in: &[(&str, &str)],
    parse: fn(&str) -> Result<T, String>,
    problems: &mut Vec<String>,
) -> BTreeMap<String, T> {
    let mut found = BTreeMap::new();
    for (key, text) in built_in {
        found.insert(key.to_string(), parse(text).expect("built-in files are tested"));
    }
    for path in toml_files(kind, roots) {
        let key = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        if key.chars().any(char::is_control) {
            problems.push(format!("{kind}: a file name contains unprintable characters"));
            continue;
        }
        match read(&path).and_then(|text| parse(&text)) {
            Ok(item) => {
                found.insert(key, item);
            }
            // A built-in version of the same name stays in use.
            Err(why) => problems.push(format!("{kind}/{key}.toml: {why}")),
        }
    }
    found
}

fn read(path: &Path) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > LARGEST_FILE {
        return Err("not a file, or too large".into());
    }
    fs::read_to_string(path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn density_follows_from_height() {
        let designs = Library::from(Vec::new()).designs();
        let level = |key: &str| designs.iter().find(|d| d.recipe == key).unwrap().level;
        assert_eq!([level("cottage"), level("townhouse"), level("corner_shop"), level("silos")], [1; 4]);
        assert_eq!([level("apartments"), level("office"), level("factory")], [2; 3]);
        assert_eq!([level("skyscraper"), level("residential_tower")], [3; 2]);
    }

    #[test]
    fn player_files_are_noticed_and_mistakes_fall_back_to_the_built_in() {
        let root = env::temp_dir().join(format!("omarcity-test-{}", std::process::id()));
        fs::create_dir_all(root.join("buildings")).unwrap();
        let mut library = Library::from(vec![root.clone()]);
        assert!(library.recipes.contains_key("cottage"));
        assert!(!library.refresh());

        let part = "[[part]]\nshape = \"box\"\nsize = [20, 20]\nheight = 9";
        let mine = format!("name = \"Mine\"\nzone = \"civic\"\nsize = [1, 1]\n{part}");
        fs::write(root.join("buildings/mine.toml"), &mine).unwrap();
        fs::write(root.join("buildings/cottage.toml"), &mine).unwrap();
        assert!(library.refresh());
        assert_eq!(library.recipes["mine"].name, "Mine");
        assert_eq!(library.recipes["cottage"].name, "Mine");
        assert!(library.problems.is_empty());

        fs::write(root.join("buildings/cottage.toml"), "oops").unwrap();
        assert!(library.refresh());
        assert_eq!(library.recipes["cottage"].name, "Cottage");
        assert_eq!(library.problems.len(), 1);
        assert!(library.problems[0].contains("cottage.toml"));

        fs::remove_dir_all(&root).unwrap();
        assert!(library.refresh());
        assert!(!library.recipes.contains_key("mine"));
    }
}
