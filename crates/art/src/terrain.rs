//! Ground, water, roads and trees. These use the same renderer and styles as buildings.

use crate::geometry::{Bounds, Solid};
use crate::recipe::{pine, tree};
use crate::render::{Scene, Sprite, canvas, pixel_on_ground, textured};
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

fn grass_at(style: &Style, pixel: (i32, i32), seed: u32) -> Rgb {
    let paint = Paint { color: style.land.grass, ..style.paint("grass", 0).unwrap() };
    textured(&paint, 0.0, 0.0, pixel, seed)
}

/// Draws solids standing on a tile whose ground is coloured by `ground`.
fn tile_scene(
    style: &Style,
    seed: u32,
    solids: Vec<Solid>,
    ground: impl Fn(f32, f32, (i32, i32)) -> Rgb,
) -> Sprite {
    let tallest = solids.iter().map(|s| s.bounds.max[2]).fold(0.0, f32::max).ceil() as i32;
    let scene = Scene { solids, style, seed };
    canvas(-32, -tallest - 1, 32, 32, |px, py| {
        let color = |x, y| on_tile(x, y).then(|| ground(x, y, (px, py)));
        scene.trace(px, py, color).map(|hit| hit.color)
    })
}

pub fn grass(style: &Style, seed: u32) -> Sprite {
    tile_scene(style, seed, Vec::new(), |_, _, pixel| grass_at(style, pixel, seed))
}

pub fn trees(style: &Style, seed: u32) -> Sprite {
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
        let shape = |r: f32, h: f32| Bounds { min: [x - r, y - r, 0.0], max: [x + r, y + r, h] };
        if conifers {
            pine(shape(radius * 0.8, height * 1.25), style, own_seed, &mut solids);
        } else {
            tree(shape(radius, height), style, own_seed, &mut solids);
        }
    }
    tile_scene(style, seed, solids, |_, _, pixel| grass_at(style, pixel, seed))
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

const HALF_ROAD: f32 = 10.0;

pub(crate) fn road_surface(style: &Style, mask: u8, x: f32, y: f32, pixel: (i32, i32)) -> Rgb {
    let land = &style.land;
    let (dx, dy) = (x - TILE / 2.0, y - TILE / 2.0);
    let arms = mask.count_ones();
    // How deep inside the asphalt this point is. Negative means outside.
    let core = HALF_ROAD - dx.abs().max(dy.abs());
    let mut inside = core;
    for (bit, forward, sideways) in [(NORTH, -dy, dx), (EAST, dx, dy), (SOUTH, dy, dx), (WEST, -dx, dy)] {
        if mask & bit != 0 && forward > 0.0 {
            inside = inside.max(HALF_ROAD - sideways.abs());
        }
    }
    if inside < 0.0 {
        if inside > -1.5 {
            return land.pavement.lit(1.14);
        }
        let joint = x.rem_euclid(4.0) < 1.0 || y.rem_euclid(4.0) < 1.0;
        return land.pavement.lit(if joint { 0.94 } else { 1.0 });
    }
    let asphalt = land.asphalt.lit(0.97 + 0.06 * speckle(pixel.0, pixel.1, 5));
    let along_x = mask & !(EAST | WEST) == 0 && mask != 0;
    let along_y = mask & !(NORTH | SOUTH) == 0 && mask != 0;
    if arms <= 2 && (along_x || along_y) {
        let (forward, sideways) = if along_x { (x, dy) } else { (y, dx) };
        if sideways.abs() < 0.8 && (forward + 2.0).rem_euclid(8.0) < 4.0 {
            return land.paint;
        }
    }
    if arms >= 3 {
        for (bit, forward, sideways) in [(NORTH, -dy, dx), (EAST, dx, dy), (SOUTH, dy, dx), (WEST, -dx, dy)] {
            let crossing = mask & bit != 0 && (11.5..14.5).contains(&forward);
            if crossing && (sideways + HALF_ROAD).rem_euclid(4.0) < 2.0 {
                return land.paint;
            }
        }
    }
    asphalt
}

/// A road on land. `mask` says which sides connect. Straight roads sometimes get street trees.
pub fn road(style: &Style, mask: u8, seed: u32) -> Sprite {
    let mut solids = Vec::new();
    let straight = mask == EAST | WEST || mask == NORTH | SOUTH;
    if straight && seed % 4 == 1 {
        for place in [8.0, 24.0] {
            let (x, y) = if mask & EAST != 0 { (place, 3.0) } else { (3.0, place) };
            let bounds = Bounds { min: [x - 2.8, y - 2.8, 0.0], max: [x + 2.8, y + 2.8, 10.0] };
            tree(bounds, style, seed, &mut solids);
        }
    }
    tile_scene(style, seed, solids, |x, y, pixel| road_surface(style, mask, x, y, pixel))
}

/// The two edges of the map that face the viewer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Edge {
    East,
    South,
}

/// The cut side of the map below its front edge, so the world looks like a slab of earth.
pub fn edge(style: &Style, side: Edge, is_water: bool) -> Sprite {
    const DEPTH: i32 = 18;
    let (left, right, light) = match side {
        Edge::East => (0, 32, 0.6),
        Edge::South => (-32, 0, 0.84),
    };
    canvas(left, 0, right, 32 + DEPTH, |px, py| {
        // Distance below the edge of the diamond in this column.
        let rim = 32.0 - (px as f32 + 0.5).abs() / 2.0;
        let down = py as f32 + 0.5 - rim;
        if !(0.0..DEPTH as f32).contains(&down) {
            return None;
        }
        let land = &style.land;
        let color = if is_water && down < 9.0 {
            land.water.lit(0.9)
        } else if !is_water && down < 2.0 {
            land.grass
        } else {
            let layer = (down / 5.0).floor();
            land.earth.lit(1.0 - 0.09 * layer + 0.06 * speckle(px, py, 9))
        };
        Some(color.lit(light))
    })
}

/// A diamond for highlighting a tile: a clear outline with a faint fill. White, to be tinted.
pub fn marker() -> Sprite {
    let mut sprite = canvas(-32, 0, 32, 32, |px, py| {
        let [x, y, _] = pixel_on_ground(px, py);
        on_tile(x, y).then_some(Rgb(255, 255, 255))
    });
    for i in 0..(sprite.width * sprite.height) {
        let (px, py) = (i % sprite.width + sprite.left, i / sprite.width + sprite.top);
        let [x, y, _] = pixel_on_ground(px, py);
        if on_tile(x, y) {
            let edge = x.min(y).min(TILE - x).min(TILE - y);
            sprite.pixels[(i * 4 + 3) as usize] = if edge < 1.0 { 255 } else { 70 };
        }
    }
    sprite
}
