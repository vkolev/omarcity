//! Building recipes: small text files that describe a building as a stack of simple parts.

use serde::Deserialize;

use crate::facing::Facing;
use crate::geometry::{Bounds, Solid};
use crate::style::{Door, MATERIALS, Paint, Style, WindowPattern};
use crate::{Dice, TILE};

/// Shared recipes come from strangers, so a recipe can never ask for unbounded work.
const MOST_PARTS: usize = 64;
const MOST_COPIES: u32 = 16;
const LARGEST_LOT: i32 = 4;
const TALLEST: f32 = 320.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Zone {
    Residential,
    Commercial,
    Industrial,
    Civic,
}

impl Zone {
    pub fn name(self) -> &'static str {
        match self {
            Zone::Residential => "residential",
            Zone::Commercial => "commercial",
            Zone::Industrial => "industrial",
            Zone::Civic => "civic",
        }
    }
}

/// What a public building does. How well, and at what price, is up to the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServiceKind {
    Fire,
    Police,
    School,
    Hospital,
    Government,
    Culture,
}

/// Which landmark a building is. How it is earned, and what it does, is up to the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LandmarkKind {
    Lighthouse,
    Observatory,
    PalmHouse,
    Opera,
    TradeHall,
    TvTower,
    Memorial,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Shape {
    Box,
    Gable,
    Hip,
    Pyramid,
    Shed,
    Cylinder,
    Cone,
    Dome,
    Tree,
    Pine,
}

/// Either one number, or `[low, high]` to pick between.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(untagged)]
enum Amount {
    Exact(f32),
    Range([f32; 2]),
}

impl Amount {
    fn ends(self) -> [f32; 2] {
        match self {
            Amount::Exact(v) => [v, v],
            Amount::Range(r) => r,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Repeat {
    count: u32,
    step: [f32; 2],
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Part {
    shape: Shape,
    /// A name, so that later parts can stand on this one.
    id: Option<String>,
    /// Stand on top of the part with this id, instead of on the ground.
    on: Option<String>,
    /// Corner on the lot, or on the part below. 32 units per tile.
    at: Option<[f32; 2]>,
    /// Width and depth. Left out, it fills the part below.
    size: Option<[f32; 2]>,
    /// Shrinks the part on every side. Negative values overhang.
    #[serde(default)]
    inset: f32,
    height: Option<Amount>,
    /// Height in whole floors, instead of units.
    floors: Option<Amount>,
    material: Option<String>,
    /// Material of a flat roof, or of the wall under a sloped one.
    top: Option<String>,
    wall: Option<String>,
    #[serde(default)]
    windows: WindowPattern,
    #[serde(default)]
    door: Door,
    /// Direction of the ridge: "x" or "y". Left out, it follows the longer side.
    ridge: Option<Ridge>,
    /// How often the part appears, from 0 to 1.
    chance: Option<f32>,
    /// Of all parts with the same `pick`, exactly one is used.
    pick: Option<String>,
    repeat: Option<Repeat>,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Ridge {
    X,
    Y,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub name: String,
    pub zone: Zone,
    pub service: Option<ServiceKind>,
    pub landmark: Option<LandmarkKind>,
    /// Tiles.
    pub size: [i32; 2],
    #[serde(default = "grass")]
    ground: String,
    /// Square buildings may be mirrored for variety. Turn off if that looks wrong.
    #[serde(default = "yes")]
    mirror: bool,
    #[serde(rename = "part")]
    parts: Vec<Part>,
}

fn grass() -> String {
    "grass".into()
}

fn yes() -> bool {
    true
}

impl Recipe {
    pub fn parse(text: &str) -> Result<Self, String> {
        let recipe: Recipe = toml::from_str(text).map_err(|e| e.to_string())?;
        recipe.validate()?;
        Ok(recipe)
    }

    fn validate(&self) -> Result<(), String> {
        crate::check_name(&self.name)?;
        if self.size.iter().any(|s| !(1..=LARGEST_LOT).contains(s)) {
            return Err(format!("size must be 1 to {LARGEST_LOT} tiles"));
        }
        if self.service.is_some() && self.zone != Zone::Civic {
            return Err("only civic buildings can have a service".into());
        }
        if self.landmark.is_some() && (self.zone != Zone::Civic || self.service.is_some()) {
            return Err("a landmark has to be civic, and has no service".into());
        }
        if self.parts.is_empty() || self.parts.len() > MOST_PARTS {
            return Err(format!("a building needs 1 to {MOST_PARTS} parts"));
        }
        let known = |name: &str| {
            MATERIALS
                .contains(&name)
                .then_some(())
                .ok_or_else(|| format!("unknown material \"{name}\", use one of: {}", MATERIALS.join(", ")))
        };
        known(&self.ground)?;
        for (i, part) in self.parts.iter().enumerate() {
            let fail = |why: &str| Err(format!("part {}: {why}", i + 1));
            for name in [&part.material, &part.top, &part.wall].into_iter().flatten() {
                known(name).map_err(|e| format!("part {}: {e}", i + 1))?;
            }
            if let Some(on) = &part.on {
                if !self.parts[..i].iter().any(|p| p.id.as_ref() == Some(on)) {
                    return fail(&format!("no earlier part has id \"{on}\""));
                }
            } else if part.size.is_none() {
                return fail("needs a size, or something to stand on");
            }
            if part.height.is_some() == part.floors.is_some() {
                return fail("needs either height or floors");
            }
            let [low, high] = part.height.or(part.floors).unwrap().ends();
            if !(low > 0.0 && high >= low && high <= TALLEST) {
                return fail("height or floors is out of range");
            }
            let mut numbers = vec![part.inset, part.chance.unwrap_or(1.0)];
            numbers.extend(part.at.into_iter().chain(part.size).flatten());
            if let Some(r) = part.repeat {
                numbers.extend(r.step);
                if !(1..=MOST_COPIES).contains(&r.count) {
                    return fail(&format!("repeat.count must be 1 to {MOST_COPIES}"));
                }
            }
            if numbers.iter().any(|n| !n.is_finite() || n.abs() > 1000.0) {
                return fail("a number is out of range");
            }
        }
        Ok(())
    }

    /// How tall the building usually is, in units.
    pub fn height(&self, style: &Style) -> f32 {
        const SAMPLES: u32 = 8;
        let tallest = |seed| self.assemble(style, seed).iter().map(|s| s.bounds.max[2]).fold(0.0, f32::max);
        (0..SAMPLES).map(tallest).sum::<f32>() / SAMPLES as f32
    }

    pub(crate) fn ground(&self) -> &str {
        &self.ground
    }

    /// The side it looks to as drawn: where its first door is, or else the lower left wall.
    pub fn front(&self) -> Facing {
        self.parts.iter().find_map(|part| part.door.wall()).unwrap_or(Facing::South)
    }

    /// Square buildings are mirrored at random. The first roll of the dice decides.
    fn is_mirrored(&self, dice: &mut Dice) -> bool {
        self.mirror && self.size[0] == self.size[1] && dice.unit() < 0.5
    }

    /// One variation, turned so that its front looks towards `facing`, and its lot in tiles.
    /// Without a facing it stands as drawn.
    pub(crate) fn assemble_facing(
        &self,
        style: &Style,
        seed: u32,
        facing: Option<Facing>,
    ) -> (Vec<Solid>, [i32; 2]) {
        let mirrored = self.is_mirrored(&mut Dice::new(seed));
        let front = if mirrored { mirror(self.front()) } else { self.front() };
        let (mut solids, mut lot) = (self.assemble(style, seed), self.size);
        for _ in 0..facing.map_or(0, |facing| facing.quarters_from(front)) {
            let depth = lot[1] as f32 * TILE;
            solids = solids.into_iter().map(|solid| solid.turned(depth)).collect();
            lot = [lot[1], lot[0]];
        }
        (solids, lot)
    }

    /// Rolls the dice and builds one variation.
    pub(crate) fn assemble(&self, style: &Style, seed: u32) -> Vec<Solid> {
        let mut dice = Dice::new(seed);
        let mirrored = self.is_mirrored(&mut dice);
        let lot = [self.size[0] as f32 * TILE, self.size[1] as f32 * TILE];
        let mut solids = Vec::new();
        // Bounds are None for parts that were left out, so parts standing on them vanish too.
        let mut placed: Vec<Option<Bounds>> = Vec::new();

        for (i, part) in self.parts.iter().enumerate() {
            // Always roll the same dice, so one optional part does not reshuffle the rest.
            let (appears, height_roll, tree_seed) = (dice.unit(), dice.unit(), dice.next());
            let chosen = part.pick.as_ref().is_none_or(|group| {
                let same: Vec<usize> =
                    (0..self.parts.len()).filter(|&j| self.parts[j].pick.as_ref() == Some(group)).collect();
                let name: i32 = group.bytes().map(i32::from).sum();
                let roll = crate::speckle(name, 1, seed) * same.len() as f32;
                same[(roll as usize).min(same.len() - 1)] == i
            });
            let below = match &part.on {
                None => Some(None),
                Some(id) => {
                    let candidates = (0..i).filter(|&j| self.parts[j].id.as_ref() == Some(id));
                    candidates.filter_map(|j| placed[j].map(|b| (j, b))).next_back().map(Some)
                }
            };
            let Some(below) = below.filter(|_| chosen && appears < part.chance.unwrap_or(1.0)) else {
                placed.push(None);
                continue;
            };

            let [low, high] = part.height.or(part.floors).unwrap().ends();
            let height = if part.floors.is_some() {
                (low + (height_roll * (high - low + 1.0)).floor()).min(high) * style.floor
            } else {
                (low + height_roll * (high - low)).round().max(low)
            };
            let base = below.map(|(_, b)| b);
            let corner = base.map_or([0.0, 0.0, 0.0], |b| [b.min[0], b.min[1], b.max[2]]);
            let at = part.at.unwrap_or([0.0, 0.0]);
            let size = part.size.unwrap_or_else(|| {
                let b = base.expect("checked by validate");
                [b.max[0] - b.min[0], b.max[1] - b.min[1]]
            });
            let bounds = Bounds {
                min: [corner[0] + at[0] + part.inset, corner[1] + at[1] + part.inset, corner[2]],
                max: [
                    corner[0] + at[0] + size[0] - part.inset,
                    corner[1] + at[1] + size[1] - part.inset,
                    (corner[2] + height).min(TALLEST),
                ],
            };
            placed.push(Some(bounds));

            let wall_below = below.and_then(|(j, _)| self.parts[j].material.as_deref());
            let repeat = part.repeat.unwrap_or(Repeat { count: 1, step: [0.0, 0.0] });
            for n in 0..repeat.count {
                let shift = |v: f32, axis: usize| v + repeat.step[axis] * n as f32;
                let mut b = bounds;
                for axis in 0..2 {
                    // Nothing may stick out of the lot, or it would be drawn over its neighbours.
                    b.min[axis] = shift(b.min[axis], axis).clamp(0.0, lot[axis]);
                    b.max[axis] = shift(b.max[axis], axis).clamp(0.0, lot[axis]);
                }
                if (0..3).any(|a| b.max[a] - b.min[a] < 0.5) {
                    continue;
                }
                if mirrored {
                    b.min.swap(0, 1);
                    b.max.swap(0, 1);
                }
                part.solids(b, style, seed, tree_seed.wrapping_add(n), wall_below, mirrored, &mut solids);
            }
        }
        solids
    }
}

impl Part {
    #[allow(clippy::too_many_arguments)]
    fn solids(
        &self,
        b: Bounds,
        style: &Style,
        seed: u32,
        own_seed: u32,
        wall_below: Option<&str>,
        mirrored: bool,
        out: &mut Vec<Solid>,
    ) {
        let paint = |name: &str| style.paint(name, seed).expect("checked by validate");
        let material = self.material.as_deref();
        let roof = paint(material.unwrap_or("roof"));
        let gable_wall = paint(self.wall.as_deref().or(wall_below).unwrap_or("plaster"));
        let ridge_along_x = match self.ridge {
            Some(ridge) => (ridge == Ridge::X) != mirrored,
            None => b.max[0] - b.min[0] >= b.max[1] - b.min[1],
        };
        out.push(match self.shape {
            Shape::Box | Shape::Cylinder => {
                let mut wall = paint(material.unwrap_or("plaster"));
                wall.windows = self.windows;
                wall.door = self.door.wall().map(|wall| if mirrored { mirror(wall) } else { wall });
                let mut top = paint(self.top.as_deref().or(material).unwrap_or("concrete"));
                if self.shape == Shape::Cylinder {
                    Solid::round(b, wall, top, false)
                } else {
                    top.rim = b.max[0] - b.min[0] > 7.0 && b.max[1] - b.min[1] > 7.0;
                    Solid::cuboid(b, wall, top)
                }
            }
            Shape::Gable => Solid::gable(b, gable_wall, roof, ridge_along_x),
            Shape::Hip => Solid::hip(b, gable_wall, roof),
            Shape::Pyramid => Solid::pyramid(b, gable_wall, roof),
            Shape::Shed => Solid::shed(b, gable_wall, roof, ridge_along_x),
            Shape::Cone => Solid::round(b, roof.clone(), roof, true),
            Shape::Dome => Solid::dome(b, roof),
            Shape::Tree => return tree(b, style, own_seed, out),
            Shape::Pine => return pine(b, style, own_seed, out),
        });
    }
}

/// Where a wall ends up when x and y swap places.
fn mirror(wall: Facing) -> Facing {
    match wall {
        Facing::North => Facing::West,
        Facing::East => Facing::South,
        Facing::South => Facing::East,
        Facing::West => Facing::North,
    }
}

fn plant_paint(style: &Style, material: &str, seed: u32) -> Paint {
    style.paint(material, seed).expect("every style has the standard materials")
}

fn around(x: f32, y: f32, radius: f32, z: f32, height: f32) -> Bounds {
    Bounds { min: [x - radius, y - radius, z], max: [x + radius, y + radius, z + height] }
}

/// A round tree that fills the bounds.
pub(crate) fn tree(b: Bounds, style: &Style, seed: u32, out: &mut Vec<Solid>) {
    let mut dice = Dice::new(seed);
    let (x, y) = ((b.min[0] + b.max[0]) / 2.0, (b.min[1] + b.max[1]) / 2.0);
    let radius = (b.max[0] - b.min[0]).min(b.max[1] - b.min[1]) / 2.0;
    let (z, height) = (b.min[2], b.max[2] - b.min[2]);
    let (leaves, trunk) = (plant_paint(style, "leaves", seed), plant_paint(style, "trunk", seed));
    out.push(Solid::round(around(x, y, 0.9, z, height * 0.5), trunk.clone(), trunk, false));
    out.push(Solid::ball(around(x, y, radius * 0.9, z + height * 0.25, height * 0.75), leaves.clone()));
    for _ in 0..2 {
        let r = radius * 0.62;
        let reach = radius - r;
        let (dx, dy) = (dice.between(-reach, reach), dice.between(-reach, reach));
        let low = z + height * dice.between(0.2, 0.4);
        out.push(Solid::ball(around(x + dx, y + dy, r, low, height * 0.5), leaves.clone()));
    }
}

/// A conifer that fills the bounds.
pub(crate) fn pine(b: Bounds, style: &Style, seed: u32, out: &mut Vec<Solid>) {
    let (x, y) = ((b.min[0] + b.max[0]) / 2.0, (b.min[1] + b.max[1]) / 2.0);
    let radius = (b.max[0] - b.min[0]).min(b.max[1] - b.min[1]) / 2.0;
    let (z, height) = (b.min[2], b.max[2] - b.min[2]);
    let (mut leaves, trunk) = (plant_paint(style, "leaves", seed), plant_paint(style, "trunk", seed));
    leaves.color = leaves.color.lit(0.82);
    out.push(Solid::round(around(x, y, 0.8, z, height * 0.3), trunk.clone(), trunk, false));
    for (low, size, tall) in [(0.15, 1.0, 0.5), (0.38, 0.78, 0.4), (0.6, 0.52, 0.4)] {
        let bounds = around(x, y, radius * size, z + height * low, height * tall);
        out.push(Solid::round(bounds, leaves.clone(), leaves.clone(), true));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: &str = "name = \"Test\"\nzone = \"civic\"\nsize = [1, 1]\n";

    fn error(rest: &str) -> String {
        Recipe::parse(&format!("{START}{rest}")).unwrap_err()
    }

    #[test]
    fn mistakes_are_explained() {
        assert!(error("[[part]]\nshape = \"box\"\nsize = [9, 9]").contains("height or floors"));
        assert!(error("[[part]]\nshape = \"box\"\nheight = 4").contains("needs a size"));
        assert!(error("[[part]]\nshape = \"blob\"\nheight = 4").contains("blob"));
        assert!(error("[[part]]\nshape = \"box\"\non = \"x\"\nheight = 4").contains("\"x\""));
        assert!(
            error("[[part]]\nshape = \"box\"\nsize = [9, 9]\nheight = 4\nmaterial = \"cheese\"")
                .contains("cheese")
        );
        assert!(error("[[part]]\nshape = \"box\"\nsize = [9, 9]\nheigth = 4").contains("heigth"));
    }

    #[test]
    fn unreasonable_recipes_are_refused() {
        let part = "[[part]]\nshape = \"box\"\nsize = [9, 9]\n";
        assert!(error(&format!("{part}height = 1e9")).contains("out of range"));
        assert!(error(&format!("{part}height = nan")).contains("out of range"));
        assert!(error(&format!("{part}height = 4\ninset = inf")).contains("out of range"));
        let many = "repeat = { count = 4000000000, step = [1, 1] }";
        assert!(error(&format!("{part}height = 4\n{many}")).contains("repeat.count"));
        assert!(error(&format!("{part}height = 4\n").repeat(65)).contains("parts"));
        assert!(Recipe::parse("name = \"T\"\nzone = \"civic\"\nsize = [99, 1]\npart = []").is_err());
        let both = "service = \"fire\"\nlandmark = \"opera\"\n";
        assert!(error(&format!("{both}{part}height = 4")).contains("landmark"));
    }
}
