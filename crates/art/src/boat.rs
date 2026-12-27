//! Boats and ships, seen from four sides.

use crate::geometry::Solid;
use crate::render::{Scene, Sprite, canvas};
use crate::style::{Paint, Rgb, Style};
use crate::vehicle::{WAYS, block};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Boat {
    /// The number picks a color.
    Sail(u8),
    Fishing(u8),
    /// Carries what the industry of the city makes.
    Cargo(u8),
}

impl Boat {
    /// In units, from end to end.
    pub fn length(self) -> f32 {
        match self {
            Boat::Sail(_) => 11.0,
            Boat::Fishing(_) => 13.0,
            Boat::Cargo(_) => 28.0,
        }
    }
}

/// `facing` is 0 for +x, 1 for +y, 2 for -x and 3 for -y. The middle of the boat is at 0, 0, on the
/// surface of the water.
pub fn boat(style: &Style, kind: Boat, facing: u8) -> Sprite {
    let colors = &style.vehicles;
    let pick = |n: u8| colors.cars[n as usize % colors.cars.len()];
    let (white, dark, glass) = (colors.ambulance, colors.shadow, colors.glass);
    let end = kind.length() / 2.0;
    let mut solids = Vec::new();
    let mut add = |back: f32, front: f32, half: f32, low: f32, high: f32, wall: Rgb, top: Rgb| {
        solids.push(block(facing, (back, front), half, (low, high), wall, top));
    };
    // Foam at the stern.
    let foam = style.land.foam;
    match kind {
        Boat::Sail(_) => {
            add(-end - 3.0, -end, 0.8, 0.0, 0.1, foam, foam);
            add(-end, end - 3.0, 2.0, 0.0, 2.0, white, style.materials["wood"].colors[0]);
            add(end - 3.0, end - 1.0, 1.3, 0.0, 2.2, white, white);
            add(end - 1.0, end, 0.6, 0.4, 2.4, white, white);
            add(0.8, 1.4, 0.3, 2.0, 21.0, dark, dark);
        }
        Boat::Fishing(n) => {
            add(-end - 4.0, -end, 1.2, 0.0, 0.1, foam, foam);
            add(-end, end - 3.5, 2.6, 0.0, 2.6, pick(n), style.materials["wood"].colors[0]);
            add(end - 3.5, end - 1.5, 1.8, 0.0, 3.2, pick(n), white);
            add(end - 1.5, end, 0.8, 0.6, 3.6, pick(n), white);
            add(-0.5, 2.8, 1.7, 2.6, 6.4, white, white);
            add(2.8, 3.1, 1.5, 4.2, 5.8, glass, glass);
            add(-4.2, -3.8, 0.3, 2.6, 10.0, dark, dark);
        }
        Boat::Cargo(n) => {
            let hull = colors.fire.mix(dark, 0.45);
            add(-end - 5.0, -end, 2.4, 0.0, 0.1, foam, foam);
            add(-end, end - 5.0, 4.4, 0.0, 1.2, hull, hull);
            add(-end, end - 5.0, 4.4, 1.2, 4.6, dark, colors.cargo.lit(0.7));
            add(end - 5.0, end - 2.0, 3.0, 0.0, 5.4, dark, colors.cargo);
            add(end - 2.0, end, 1.4, 0.6, 6.0, dark, colors.cargo);
            // Containers, two high in the middle.
            for i in 0..3u8 {
                let back = -end + 7.5 + i as f32 * 5.2;
                for (side, color) in [(-1.0, pick(n + i)), (1.0, pick(n + i + 3))] {
                    let high = if i == 1 || side < 0.0 { 10.6 } else { 7.6 };
                    let half = (back, back + 4.8);
                    let (low, wall, top) = (4.6, color, color.lit(1.1));
                    // `block` is symmetric, so a stack beside the middle is shifted afterwards.
                    solids.push(
                        block(facing, half, 1.9, (low, high), wall, top).shifted(aside(facing, side * 2.1)),
                    );
                }
            }
            solids.push(block(facing, (-end + 1.0, -end + 5.5), 3.6, (4.6, 12.0), white, white));
            solids.push(block(facing, (-end + 1.5, -end + 5.7), 3.4, (9.0, 10.8), glass, white));
            solids.push(block(facing, (-end + 1.6, -end + 3.6), 1.0, (12.0, 15.5), pick(n), dark));
        }
    }
    if let Boat::Sail(n) = kind {
        // Highest at the mast and falling towards the stern, with a smaller sail in front.
        let forward = WAYS[facing as usize % 4];
        let along_x = forward.0 != 0.0;
        let ahead = forward.0 + forward.1 > 0.0;
        let cloth = |color: Rgb| Paint::plain(color);
        let mut sail = |back: f32, front: f32, heights: (f32, f32), color: Rgb| {
            let (ends, high) =
                if ahead { ((back, front), heights) } else { ((-front, -back), (heights.1, heights.0)) };
            solids.push(Solid::bar(
                along_x,
                ends,
                (-0.25, 0.25),
                (4.0, 4.0),
                high,
                cloth(color),
                cloth(color),
            ));
        };
        sail(-4.8, 0.8, (5.0, 20.0), white.lit(1.05));
        sail(1.4, 5.0, (16.0, 4.5), if n % 2 == 0 { pick(n) } else { white });
    }
    let scene = Scene { solids, style, seed: 0 };
    canvas(-32, -36, 32, 24, |px, py| scene.trace(px, py, |_, _| None).map(|hit| hit.color))
}

/// A distance to the right of someone who looks this way.
fn aside(facing: u8, distance: f32) -> (f32, f32) {
    let forward = WAYS[facing as usize % 4];
    (-forward.1 * distance, forward.0 * distance)
}
