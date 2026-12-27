//! Ground, water, roads and trees. These use the same renderer and styles as buildings.

use crate::geometry::{Bounds, Solid};
use crate::recipe::{pine, tree};
use crate::render::{Scene, Sprite, canvas, pixel_on_ground, textured};
use crate::slope::{STEP, Slope};
use crate::style::{Paint, Rgb, Style};
use crate::{Dice, TILE, speckle};

const NORTH: u8 = 1;
const EAST: u8 = 2;
const SOUTH: u8 = 4;
const WEST: u8 = 8;

/// How far the water lies below the land.
const WATER_DEPTH: f32 = 5.0;

fn on_tile(x: f32, y: f32) -> bool {
    (0.0..TILE).contains(&x) && (0.0..TILE).contains(&y)
}

/// Grass at a place on the tile. Slopes show the edges of their tiles, which makes hills easier to read.
pub(crate) fn grass_at(style: &Style, slope: Slope, at: (f32, f32), pixel: (i32, i32), seed: u32) -> Rgb {
    let paint = Paint { color: style.land.grass, ..style.paint("grass", 0).unwrap() };
    let line = slope != Slope::FLAT && at.0.min(at.1) < 1.0;
    textured(&paint, 0.0, 0.0, pixel, seed).lit(if line { 0.9 } else { 1.0 })
}

/// Draws solids standing on a tile whose ground is coloured by `ground`.
pub(crate) fn tile_scene(
    style: &Style,
    seed: u32,
    slope: Slope,
    solids: Vec<Solid>,
    ground: impl Fn(f32, f32, (i32, i32)) -> Rgb,
) -> Sprite {
    let highest = slope.0.into_iter().max().unwrap_or(0) as f32 * STEP;
    let tallest = solids.iter().map(|s| s.bounds.max[2]).fold(highest, f32::max).ceil() as i32;
    let scene = Scene { solids, style, seed };
    canvas(-32, -tallest - 1, 32, 32, |px, py| {
        let ground = || {
            let point = slope.seen_at(px, py)?;
            Some((ground(point[0], point[1], (px, py)), point, slope.normal(point[0], point[1])))
        };
        scene.trace_on(px, py, ground).map(|hit| hit.color)
    })
}

pub fn grass(style: &Style, seed: u32, slope: Slope) -> Sprite {
    tile_scene(style, seed, slope, Vec::new(), |x, y, pixel| grass_at(style, slope, (x, y), pixel, seed))
}

pub fn trees(style: &Style, seed: u32, slope: Slope) -> Sprite {
    let mut dice = Dice::new(seed);
    let mut solids = Vec::new();
    let conifers = dice.unit() < 0.4;
    // One tree per quarter of the tile, so they spread out. Sometimes one is missing.
    for (qx, qy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        let radius = dice.between(4.5, 6.5);
        let (x, y) = (qx * 16.0 + dice.between(7.0, 9.0), qy * 16.0 + dice.between(7.0, 9.0));
        let (height, own_seed, missing) = (dice.between(13.0, 19.0), dice.next(), dice.unit() < 0.2);
        if missing {
            continue;
        }
        let foot = slope.height(x, y);
        let shape = |r: f32, h: f32| Bounds { min: [x - r, y - r, foot], max: [x + r, y + r, foot + h] };
        if conifers {
            pine(shape(radius * 0.8, height * 1.25), style, own_seed, &mut solids);
        } else {
            tree(shape(radius, height), style, own_seed, &mut solids);
        }
    }
    tile_scene(style, seed, slope, solids, |x, y, pixel| grass_at(style, slope, (x, y), pixel, seed))
}

/// Water, `frame` 0 to 3. Where there is land to the north or west its bank is visible, because
/// water lies lower. `shaded` is for water under a bridge.
pub fn water(style: &Style, land_north: bool, land_west: bool, frame: u32, shaded: bool) -> Sprite {
    let land = &style.land;
    canvas(-32, 0, 32, 32, |px, py| {
        let [gx, gy, _] = pixel_on_ground(px, py);
        // Only the tile's own diamond, so neighbouring water never overlaps.
        if !on_tile(gx, gy) {
            return None;
        }
        // Follow the ray down to the water, unless it meets a bank first.
        let (x, y) = (gx - WATER_DEPTH, gy - WATER_DEPTH);
        if x < 0.0 || y < 0.0 {
            // It crosses whichever side is closer.
            let north = gy < gx;
            let (is_land, depth, side) = if north { (land_north, gy, 0.86) } else { (land_west, gx, 0.62) };
            if is_land {
                let color = if depth < 1.0 { land.grass } else { land.earth };
                return Some(color.lit(side + 0.06 * speckle(px, py, 3)));
            }
        }
        let near_bank = (land_north && y < 1.5) || (land_west && x < 1.5);
        let dim = if shaded { 0.72 } else { 1.0 };
        if near_bank && speckle(px / 2, py, frame / 2) < 0.7 {
            return Some(land.foam.lit(dim));
        }
        // Short horizontal glints that drift and fade.
        let glint = speckle(px.div_euclid(5), py, 11);
        let phase = (glint * 97.0) as u32 % 4;
        let light = if glint > 0.94 && (phase + frame) % 4 < 2 { 1.16 } else { 1.0 };
        Some(land.water.lit(light * dim))
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RoadKind {
    Street,
    Avenue,
    Highway,
}

impl RoadKind {
    /// From the middle to the edge of the asphalt.
    fn half(self) -> f32 {
        [10.0, 13.0, 14.0][self as usize]
    }
}

/// One tile of road, and the kinds of road that it joins to the north, east, south and west.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RoadTile {
    pub kind: RoadKind,
    pub arms: [Option<RoadKind>; 4],
}

impl RoadTile {
    /// Joins roads of its own kind on the sides in `mask`.
    pub fn new(kind: RoadKind, mask: u8) -> Self {
        Self { kind, arms: [NORTH, EAST, SOUTH, WEST].map(|bit| (mask & bit != 0).then_some(kind)) }
    }

    pub fn mask(&self) -> u8 {
        self.arms.iter().enumerate().fold(0, |mask, (i, arm)| mask | (arm.is_some() as u8) << i)
    }
}

pub(crate) fn road_surface(style: &Style, tile: RoadTile, x: f32, y: f32, pixel: (i32, i32)) -> Rgb {
    let (land, kind, half) = (&style.land, tile.kind, tile.kind.half());
    let (dx, dy) = (x - TILE / 2.0, y - TILE / 2.0);
    // For each side that connects: how far this point lies that way, how far beside the middle of the
    // road, and how wide the road is there. A narrower road narrows this one.
    let sides = [(-dy, dx), (dx, dy), (dy, dx), (-dx, dy)];
    let arms = || {
        let arm = |(arm, (forward, sideways)): (Option<RoadKind>, (f32, f32))| {
            arm.map(|other| (forward, sideways, other.half().min(half)))
        };
        tile.arms.into_iter().zip(sides).filter_map(arm)
    };
    let count = arms().count();
    // How deep inside the asphalt this point is. Negative means outside.
    let mut inside = half - dx.abs().max(dy.abs());
    for (_, sideways, half) in arms().filter(|(forward, ..)| *forward > 0.0) {
        inside = inside.max(half - sideways.abs());
    }
    if inside < 0.0 {
        if kind == RoadKind::Highway {
            // Bare concrete. Nobody walks here.
            return land.pavement.lit(if inside > -1.0 { 1.05 } else { 0.8 });
        }
        if inside > -1.5 {
            return land.pavement.lit(1.14);
        }
        let joint = x.rem_euclid(4.0) < 1.0 || y.rem_euclid(4.0) < 1.0;
        return land.pavement.lit(if joint { 0.94 } else { 1.0 });
    }
    let dark = if kind == RoadKind::Highway { 0.86 } else { 0.97 };
    let asphalt = land.asphalt.lit(dark + 0.06 * speckle(pixel.0, pixel.1, 5));
    if count >= 3 {
        // Highways have no crossings for people, only a line to stop at.
        let from = if kind == RoadKind::Street { 11.5 } else { half + 0.4 };
        let to = if kind == RoadKind::Street { 14.5 } else { TILE / 2.0 - 0.4 };
        for (forward, sideways, half) in arms() {
            let striped = kind == RoadKind::Highway || (sideways + half).rem_euclid(4.0) < 2.0;
            if (from..to).contains(&forward) && striped {
                return land.paint;
            }
        }
        return asphalt;
    }
    let mask = tile.mask();
    let straight = mask != 0 && (mask & !(EAST | WEST) == 0 || mask & !(NORTH | SOUTH) == 0);
    if mask == 0 || (kind == RoadKind::Street && !straight) {
        return asphalt;
    }
    // Distance from the middle line, which bends in a curve, and the way along it.
    let line = arms().map(|(forward, sideways, _)| (forward, sideways)).map(|(forward, sideways)| {
        let beyond = if straight || forward > 0.0 { sideways.abs() } else { dx.abs().max(dy.abs()) };
        (beyond, forward)
    });
    let (beside, _) = line.min_by(|a, b| a.0.total_cmp(&b.0)).expect("joins something");
    let along_x = if straight { mask & (EAST | WEST) != 0 } else { dx.abs() > dy.abs() };
    let along = if along_x { x } else { y };
    let dash = |length: f32| (along + length / 2.0).rem_euclid(2.0 * length) < length;
    let is_painted = match kind {
        RoadKind::Street => beside < 0.8 && dash(4.0),
        RoadKind::Avenue => {
            if beside < 1.6 {
                // A strip of grass with low hedges.
                let hedge = speckle(pixel.0 / 2, pixel.1 / 2, 8);
                return land.grass.lit(0.8 + 0.3 * hedge);
            }
            if beside < 2.4 {
                return land.pavement.lit(1.1);
            }
            (7.4..8.2).contains(&beside) && dash(4.0)
        }
        RoadKind::Highway => {
            if beside < 1.0 {
                return land.pavement.lit(1.2);
            }
            // Solid lines beside the middle and at the edge, long dashes between the lanes.
            (1.8..2.5).contains(&beside)
                || (12.2..12.9).contains(&beside)
                || ((7.2..7.9).contains(&beside) && dash(8.0))
        }
    };
    if is_painted { land.paint } else { asphalt }
}

/// A road on land. Straight streets sometimes get trees, avenues always.
pub fn road(style: &Style, tile: RoadTile, seed: u32, slope: Slope) -> Sprite {
    let mut solids = Vec::new();
    let mask = tile.mask();
    let straight = mask == EAST | WEST || mask == NORTH | SOUTH;
    let has_trees = match tile.kind {
        RoadKind::Street => seed % 4 == 1,
        RoadKind::Avenue => true,
        RoadKind::Highway => false,
    };
    if straight && has_trees {
        for place in [8.0, 24.0] {
            let (x, y) = if mask & EAST != 0 { (place, 3.0) } else { (3.0, place) };
            let foot = slope.height(x, y);
            let bounds = Bounds { min: [x - 2.8, y - 2.8, foot], max: [x + 2.8, y + 2.8, foot + 10.0] };
            tree(bounds, style, seed, &mut solids);
        }
    }
    tile_scene(style, seed, slope, solids, |x, y, pixel| road_surface(style, tile, x, y, pixel))
}

/// The stone walls below something that lies higher than the land. `heights` are those of its near,
/// right and left corner, and `drops` how far the land lies below them, all in steps.
pub fn foundation(style: &Style, heights: [u8; 3], drops: [u8; 3]) -> Sprite {
    let deepest = drops.into_iter().max().unwrap_or(0) as i32 * STEP as i32;
    let highest = heights.into_iter().max().unwrap_or(0) as i32 * STEP as i32;
    canvas(-32, -highest, 32, 32 + deepest, |px, py| {
        let across = (px as f32 + 0.5).abs();
        let (side, light) = if px >= 0 { (1, 0.62) } else { (2, 0.86) };
        let between = |ends: [u8; 3]| {
            let [near, far] = [ends[0], ends[side]].map(|h| h as f32 * STEP);
            near + (far - near) * across / TILE
        };
        // Height of this point of the wall, and how far it is below the top.
        let up = 32.0 - across / 2.0 - (py as f32 + 0.5);
        let down = between(heights) - up;
        if down < 0.0 || down >= between(drops) {
            return None;
        }
        if down < 1.5 {
            return Some(style.land.bridge.lit(1.12 * light));
        }
        Some(stones(style, across, up, side as i32).lit(light))
    })
}

/// A wall of stone blocks, before lighting.
fn stones(style: &Style, across: f32, up: f32, wall: i32) -> Rgb {
    let row = (up / 4.0).floor();
    let along = across + row.rem_euclid(2.0) * 4.0;
    let joint = up.rem_euclid(4.0) < 1.0 || along.rem_euclid(8.0) < 1.0;
    let block = speckle((along / 8.0) as i32 + 40 * wall, row as i32, 6);
    style.land.bridge.lit(if joint { 0.8 } else { 0.92 + 0.12 * block })
}

/// The entrance of a tunnel, cut into a slope that climbs one step towards the side `inward`: 0 for
/// -y, 1 for +x, 2 for +y and 3 for -x. `near` is the part to draw after the traffic: the top of the
/// arch where the entrance faces away from the viewer.
pub fn tunnel(style: &Style, kind: RoadKind, inward: usize, near: bool) -> Sprite {
    const HALF: f32 = TILE / 2.0;
    const ARCH: f32 = 13.0;
    const TOP: f32 = STEP + 4.5;
    let along_x = inward % 2 == 1;
    let scene = Scene { solids: Vec::new(), style, seed: 0 };
    canvas(-32, -14, 32, 32, |px, py| {
        let [gx, gy, _] = pixel_on_ground(px, py);
        if near {
            if inward == 0 || inward == 3 {
                return None;
            }
            // The upright plane at the front edge.
            let up = TILE - if along_x { gx } else { gy };
            let across = up + if along_x { gy } else { gx };
            let shown = (STEP..TOP).contains(&up) && (across - HALF).abs() < ARCH;
            let light = if along_x { 0.7 } else { 0.92 };
            let cap = if up > TOP - 1.5 { 1.2 } else { 1.0 };
            return shown.then(|| stones(style, across, up, 1).lit(light * cap));
        }
        let mask = if along_x { EAST | WEST } else { NORTH | SOUTH };
        let tile = RoadTile::new(kind, mask);
        let floor = |x, y| on_tile(x, y).then(|| road_surface(style, tile, x, y, (px, py)));
        if let Some(hit) = scene.trace(px, py, floor) {
            return Some(hit.color);
        }
        // Behind the floor are two upright planes, at x = 0 and at y = 0.
        let up = (-gx).max(-gy);
        let (x, y) = (gx + up, gy + up);
        if up <= 0.0 || !on_tile(x, y) {
            return None;
        }
        let at_x = -gx > -gy;
        let (across, light) = if at_x { (y, 0.66) } else { (x, 0.88) };
        if inward == if at_x { 3 } else { 0 } {
            let from_middle = (across - HALF).abs();
            return match up {
                u if u < STEP && from_middle < 9.5 => Some(style.vehicles.shadow.lit(0.45)),
                u if u < STEP + 1.5 && from_middle < 11.0 => Some(style.land.bridge.lit(1.2 * light)),
                u if u < STEP || (u < TOP && from_middle < ARCH) => {
                    Some(stones(style, across, up, 1).lit(light))
                }
                _ => None,
            };
        }
        // The land beside the entrance climbs towards the hill.
        let climb = across / TILE * STEP;
        let land = match (at_x, inward) {
            (true, 0) | (false, 3) => STEP - climb,
            (true, 2) | (false, 1) => climb,
            _ => 0.0,
        };
        (up < land).then(|| stones(style, across, up, 2).lit(light))
    })
}

/// The two edges of the map that face the viewer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Edge {
    East,
    South,
}

/// The cut side of the map below its front edge, so the world looks like a slab of earth. `heights`
/// belong to the near corner and the one at the side, in steps from the lowest land.
pub fn edge(style: &Style, side: Edge, is_water: bool, heights: (u8, u8)) -> Sprite {
    const DEPTH: i32 = 18;
    let (left, right, light) = match side {
        Edge::East => (0, 32, 0.6),
        Edge::South => (-32, 0, 0.84),
    };
    let (near, far) = (heights.0 as f32 * STEP, heights.1 as f32 * STEP);
    canvas(left, -(near.max(far) as i32), right, 32 + DEPTH, |px, py| {
        // Distance below the lowest land in this column, and below the ground.
        let across = (px as f32 + 0.5).abs();
        let deep = py as f32 + 0.5 - (32.0 - across / 2.0);
        let down = deep + near + (far - near) * across / TILE;
        if down < 0.0 || deep >= DEPTH as f32 {
            return None;
        }
        let land = &style.land;
        let color = if is_water && down < 9.0 {
            land.water.lit(0.9)
        } else if !is_water && down < 2.0 {
            land.grass
        } else {
            // Layers run level through every hill.
            let layer = (deep / 5.0).floor().rem_euclid(4.0);
            land.earth.lit(1.0 - 0.09 * layer + 0.06 * speckle(px, py, 9))
        };
        Some(color.lit(light))
    })
}

/// A diamond for highlighting a tile: a clear outline with a faint fill. White, to be tinted.
/// The surface of a tile in plain white, for colouring the map.
pub fn shade(slope: Slope) -> Sprite {
    let highest = slope.0.into_iter().max().unwrap_or(0) as i32 * STEP as i32;
    canvas(-32, -highest, 32, 32, |px, py| slope.seen_at(px, py).map(|_| Rgb(255, 255, 255)))
}

pub fn marker(slope: Slope) -> Sprite {
    let highest = slope.0.into_iter().max().unwrap_or(0) as i32 * STEP as i32;
    let mut sprite =
        canvas(-32, -highest, 32, 32, |px, py| slope.seen_at(px, py).map(|_| Rgb(255, 255, 255)));
    for i in 0..(sprite.width * sprite.height) {
        let (px, py) = (i % sprite.width + sprite.left, i / sprite.width + sprite.top);
        if let Some([x, y, _]) = slope.seen_at(px, py) {
            let edge = x.min(y).min(TILE - x).min(TILE - y);
            sprite.pixels[(i * 4 + 3) as usize] = if edge < 1.0 { 255 } else { 70 };
        }
    }
    sprite
}
