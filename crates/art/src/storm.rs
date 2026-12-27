//! What storms look like, and what they leave behind. Made of solids in the sun, like everything else.

use crate::geometry::{Bounds, Solid};
use crate::render::{Scene, Sprite, canvas};
use crate::slope::Slope;
use crate::style::{Paint, Style};
use crate::terrain::{RoadKind, RoadTile, grass_at, road_surface, tile_scene};
use crate::{Dice, TILE, speckle};
use std::f32::consts::TAU;

pub const STORM_FRAMES: u32 = 12;
const RINGS: usize = 13;
const RING: f32 = 8.0;

fn around(x: f32, y: f32, radius: f32, z: (f32, f32)) -> Bounds {
    Bounds { min: [x - radius, y - radius, z.0], max: [x + radius, y + radius, z.1] }
}

/// Whether the shadow of a tornado covers this place on the ground, in units from its foot. It is not part of
/// the sprite, because it lies on several tiles, and those in front would hide it.
pub fn in_storm_shadow(x: f32, y: f32) -> bool {
    (x - 10.0).hypot(y + 6.0) < 23.0
}

/// A funnel of rings below a cloud, with pieces of houses flying around it. Its foot is at 0, 0.
pub fn tornado(style: &Style, frame: u32) -> Sprite {
    let turn = frame as f32 / STORM_FRAMES as f32 * TAU;
    let grey = style.land.pavement.mix(style.vehicles.shadow, 0.3);
    let paint = |name: &str, seed| style.paint(name, seed).expect("every style has the standard materials");
    let mut solids = Vec::new();
    for n in 0..RINGS {
        let t = n as f32 / RINGS as f32;
        let radius = 2.5 + 25.0 * t.powf(1.5);
        // It sways more near the ground, where nothing holds it.
        let (angle, sway) = (turn + 0.45 * n as f32, 1.0 + 6.0 * (1.0 - t));
        let low = n as f32 * RING;
        let shape = around(sway * angle.cos(), sway * angle.sin(), radius, (low, low + RING));
        let wall = Paint::plain(grey.lit(if n % 2 == 0 { 0.92 } else { 1.08 }));
        solids.push(Solid::round(shape, wall.clone(), wall, false));
    }
    let top = RINGS as f32 * RING;
    let cloud = Paint::plain(grey.lit(0.85));
    solids.push(Solid::ball(around(0.0, 0.0, 31.0, (top - 5.0, top + 9.0)), cloud.clone()));
    for n in 0..6 {
        // Slower than the funnel: a sixth of a turn brings each puff to the place of the next.
        let angle = (n as f32 + turn / TAU) * TAU / 6.0;
        let (x, y) = (25.0 * angle.cos(), 25.0 * angle.sin());
        solids.push(Solid::ball(around(x, y, 13.0, (top - 5.0, top + 6.0)), cloud.clone()));
    }
    let dust = Paint::plain(style.land.earth.mix(style.land.pavement, 0.5));
    for n in 0..7 {
        let angle = (n as f32 + turn / TAU) * TAU / 7.0;
        let (x, y) = (9.0 * angle.cos(), 9.0 * angle.sin());
        solids.push(Solid::ball(around(x, y, 5.0, (-1.0, 7.0)), dust.clone()));
    }
    let mut dice = Dice::new(7);
    for n in 0..16 {
        let material = ["brick", "wood", "roof", "plaster", "leaves"][n % 5];
        let (up, angle) = (dice.between(8.0, 74.0), dice.between(0.0, TAU) + turn);
        let away = 12.0 + 0.2 * up + dice.between(0.0, 9.0);
        let (x, y) = (away * angle.cos(), away * angle.sin());
        let half = [dice.between(1.0, 2.4), dice.between(1.0, 2.4), dice.between(0.6, 1.4)];
        let piece = Bounds {
            min: [x - half[0], y - half[1], up - half[2]],
            max: [x + half[0], y + half[1], up + half[2]],
        };
        solids.push(Solid::cuboid(piece, paint(material, n as u32), paint(material, n as u32)));
    }
    let scene = Scene { solids, style, seed: 0 };
    canvas(-56, -(top as i32) - 40, 56, 28, |px, py| scene.trace(px, py, |_, _| None).map(|hit| hit.color))
}

/// What is left of a road, or of a building if there was none, on land or in the water.
pub fn rubble(style: &Style, road: Option<RoadKind>, on_water: bool, seed: u32, slope: Slope) -> Sprite {
    let mut dice = Dice::new(seed + 31);
    let mut solids = Vec::new();
    let paint = |name: &str, seed| style.paint(name, seed).expect("every style has the standard materials");
    if on_water {
        // The feet of the bridge, broken off at different heights.
        let stone = Paint::plain(style.land.bridge);
        for (x, y) in [(7.0, 7.0), (25.0, 8.0), (8.0, 25.0), (24.0, 24.0)] {
            let foot = around(x, y, 3.0, (-5.0, dice.between(-2.0, 6.0)));
            solids.push(Solid::cuboid(foot, stone.clone(), stone.clone()));
        }
        let scene = Scene { solids, style, seed };
        return canvas(-32, -12, 32, 38, |px, py| scene.trace(px, py, |_, _| None).map(|hit| hit.color));
    }
    let materials: &[&str] = match road {
        Some(_) => &["asphalt", "concrete", "asphalt", "pavement"],
        None => &["brick", "wood", "concrete", "plaster", "roof"],
    };
    for n in 0..if road.is_some() { 7 } else { 13 } {
        let (x, y) = (dice.between(5.0, 27.0), dice.between(5.0, 27.0));
        let (foot, high) = (slope.height(x, y), dice.between(1.0, if road.is_some() { 3.0 } else { 6.0 }));
        let (wide, deep) = (dice.between(1.2, 3.8), dice.between(1.2, 3.8));
        let piece = Bounds { min: [x - wide, y - deep, foot], max: [x + wide, y + deep, foot + high] };
        let material = materials[n % materials.len()];
        solids.push(Solid::cuboid(piece, paint(material, seed), paint(material, seed + 1)));
    }
    let whole = RoadTile::new(road.unwrap_or(RoadKind::Street), 0b1111);
    tile_scene(style, seed, slope, solids, |x, y, pixel| {
        // Patches of what was there, with bare earth between, and grass at the edge.
        let patch = speckle((x / 5.0) as i32, (y / 5.0) as i32, seed);
        let edge = x.min(y).min(TILE - x).min(TILE - y);
        if edge < 2.0 + 3.0 * patch {
            return match road {
                Some(_) if patch > 0.4 => road_surface(style, whole, x, y, pixel),
                _ => grass_at(style, slope, (x, y), pixel, seed),
            };
        }
        if road.is_some() && patch > 0.5 {
            return style.land.asphalt.lit(0.94 + 0.08 * speckle(pixel.0, pixel.1, 5));
        }
        style.land.earth.lit(0.9 + 0.16 * speckle(pixel.0, pixel.1, 9))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storms_turn_and_leave_rubble() {
        let style = Style::parse(include_str!("../../../styles/classic.toml")).unwrap();
        let frames: Vec<Sprite> = (0..STORM_FRAMES).map(|n| tornado(&style, n)).collect();
        for (i, frame) in frames.iter().enumerate() {
            assert!(frame.height > 100 && frames[..i].iter().all(|other| other != frame));
        }
        let street = rubble(&style, Some(RoadKind::Street), false, 1, Slope::FLAT);
        assert_ne!(street, rubble(&style, None, false, 1, Slope::FLAT));
        assert!(rubble(&style, Some(RoadKind::Street), true, 1, Slope::FLAT).height > 4);
    }
}
