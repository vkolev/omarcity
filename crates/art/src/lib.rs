//! Turns text recipes into pixel sprites. No image files, no graphics library.
//!
//! Space: one tile is 32 × 32 units, `z` is up, and one unit is one pixel along each axis on
//! screen. A point lands on screen at `(x - y, (x + y) / 2 - z)`.

mod boat;
mod bridge;
mod facing;
mod flame;
mod geometry;
mod icon;
mod recipe;
mod render;
mod sign;
mod slope;
mod storm;
mod style;
mod terrain;
mod vehicle;

pub use boat::{Boat, boat};
pub use bridge::{BridgeTile, bridge};
pub use facing::Facing;
pub use flame::{FLAME_FRAMES, flame};
pub use icon::{ICON, Icon, icon};
pub use recipe::{LandmarkKind, Recipe, ServiceKind, Zone};
pub use render::{Sprite, TileSprite, render_building};
pub use sign::gantry;
pub use slope::{STEP, Slope};
pub use storm::{STORM_FRAMES, in_storm_shadow, rubble, tornado};
pub use style::{Interface, Rgb, Style};
pub use terrain::{
    Edge, RoadKind, RoadTile, edge, foundation, grass, marker, road, shade, trees, tunnel, water,
};
pub use vehicle::{Vehicle, vehicle};

/// Units along one side of a tile.
pub const TILE: f32 = 32.0;

/// A small, repeatable random number generator. The same seed always draws the same building.
pub(crate) struct Dice(u64);

impl Dice {
    pub fn new(seed: u32) -> Self {
        Self(seed as u64 ^ 0xA076_1D64_78BD_642F)
    }

    pub fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (z ^ (z >> 31)) as u32
    }

    /// Between 0 and 1.
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 8) as f32 / (1u32 << 24) as f32
    }

    pub fn between(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit()
    }
}

/// A repeatable value between 0 and 1 for a pair of whole numbers.
pub(crate) fn speckle(a: i32, b: i32, seed: u32) -> f32 {
    let mixed = (a as u32).wrapping_mul(0x9E37_79B1) ^ (b as u32).wrapping_mul(0x85EB_CA77) ^ seed;
    Dice::new(mixed).unit()
}

/// Names are shown in the game, so they must be short and printable.
pub(crate) fn check_name(name: &str) -> Result<(), String> {
    let good = !name.trim().is_empty() && name.chars().count() <= 40 && !name.chars().any(char::is_control);
    good.then_some(()).ok_or_else(|| "name must be 1 to 40 printable characters".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path};

    fn files(folder: &str) -> Vec<(String, String)> {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(folder);
        let read = |entry: fs::DirEntry| {
            (entry.path().display().to_string(), fs::read_to_string(entry.path()).unwrap())
        };
        fs::read_dir(folder).unwrap().map(|entry| read(entry.unwrap())).collect()
    }

    fn style() -> Style {
        Style::parse(include_str!("../../../styles/classic.toml")).unwrap()
    }

    #[test]
    fn built_in_styles_and_recipes_are_valid() {
        for (path, text) in files("styles") {
            Style::parse(&text).unwrap_or_else(|e| panic!("{path}: {e}"));
        }
        for (path, text) in files("buildings") {
            Recipe::parse(&text).unwrap_or_else(|e| panic!("{path}: {e}"));
        }
    }

    #[test]
    fn same_seed_same_building_and_seeds_vary() {
        let recipe = Recipe::parse(include_str!("../../../buildings/cottage.toml")).unwrap();
        let first = render_building(&recipe, &style(), 1, None);
        assert_eq!(first, render_building(&recipe, &style(), 1, None));
        assert!((2..8).any(|seed| render_building(&recipe, &style(), seed, None) != first));
    }

    #[test]
    fn buildings_turn_to_face_any_side() {
        let recipe = Recipe::parse(include_str!("../../../buildings/row_houses.toml")).unwrap();
        assert_eq!((recipe.size, recipe.front()), ([2, 1], Facing::South));
        let as_drawn = render_building(&recipe, &style(), 1, None);
        assert_eq!(render_building(&recipe, &style(), 1, Some(Facing::South)), as_drawn);
        let lot = |slices: &[TileSprite]| slices.iter().map(|s| (s.x, s.y)).max().unwrap();
        assert_eq!(lot(&as_drawn), (1, 0));
        for facing in [Facing::East, Facing::West] {
            assert_eq!(lot(&render_building(&recipe, &style(), 1, Some(facing))), (0, 1), "{facing:?}");
        }
        let views: Vec<_> = Facing::ALL.map(|f| render_building(&recipe, &style(), 1, Some(f))).into();
        assert!((0..4).all(|a| (0..a).all(|b| views[a] != views[b])), "every side looks different");
    }

    /// A door is drawn where the front looks, so only on fronts that face the viewer.
    #[test]
    fn doors_turn_with_the_building() {
        let text = include_str!("../../../buildings/cottage.toml");
        let with = Recipe::parse(text).unwrap();
        let without = Recipe::parse(&text.replace("door = \"left\"", "")).unwrap();
        // Pixels that only the door changes.
        let doors = |facing| {
            let [a, b] = [&with, &without].map(|r| render_building(r, &style(), 2, Some(facing)));
            let pixels =
                |s: &[TileSprite]| s.iter().flat_map(|s| s.sprite.pixels.clone()).collect::<Vec<_>>();
            pixels(&a).iter().zip(pixels(&b)).filter(|(x, y)| **x != *y).count()
        };
        assert!(doors(Facing::South) > 0 && doors(Facing::East) > 0);
        assert_eq!((doors(Facing::North), doors(Facing::West)), (0, 0));
    }

    /// Slicing must neither lose pixels nor draw any twice.
    #[test]
    fn slices_cover_the_whole_lot_exactly_once() {
        let recipe = Recipe::parse(include_str!("../../../buildings/skyscraper.toml")).unwrap();
        let slices = render_building(&recipe, &style(), 3, None);
        assert_eq!(slices.len(), 4);
        let mut seen = std::collections::HashSet::new();
        for TileSprite { x, y, sprite } in &slices {
            for i in 0..sprite.width * sprite.height {
                if sprite.pixels[(i * 4 + 3) as usize] > 0 {
                    let px = i % sprite.width + sprite.left + (x - y) * 32;
                    let py = i / sprite.width + sprite.top + (x + y) * 16;
                    assert!(seen.insert((px, py)), "pixel {px},{py} drawn twice");
                }
            }
        }
        // The diamond of a 2 × 2 lot alone is 128 × 64 / 2 pixels.
        assert!(seen.len() > 128 * 64 / 2);
        assert!((0..64).all(|py| seen.contains(&(0, py))), "gap in the middle column");
    }

    #[test]
    fn ground_tiles_fit_together_without_gaps() {
        let tile = grass(&style(), 1, Slope::FLAT);
        let mut covered = std::collections::HashMap::new();
        for (x, y) in (0..3).flat_map(|x| (0..3).map(move |y| (x, y))) {
            for i in 0..tile.width * tile.height {
                if tile.pixels[(i * 4 + 3) as usize] > 0 {
                    let px = i % tile.width + tile.left + (x - y) * 32;
                    let py = i / tile.width + tile.top + (x + y) * 16;
                    *covered.entry((px, py)).or_insert(0) += 1;
                }
            }
        }
        assert!(covered.values().all(|&n| n == 1), "tiles overlap");
        assert!((-31..31).all(|px| covered.contains_key(&(px, 48))), "gap between tiles");
    }
}
