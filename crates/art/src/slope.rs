//! Sloped ground. Corners beside each other differ by at most one step, and a step is low enough
//! that even a slope facing away from the viewer stays visible. So land never hides other land.

use crate::TILE;
use crate::geometry::V3;
use crate::render::pixel_on_ground;

/// Units per step of height.
pub const STEP: f32 = 8.0;

/// Heights at the corners of a tile, in steps: far, right, near and left, as seen on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Slope(pub [u8; 4]);

impl Slope {
    pub const FLAT: Slope = Slope([0; 4]);

    /// The plane at a place on the tile: its height there, and how it climbs along x and y. Every
    /// tile is two triangles, folded so that a single raised corner gives an even slope.
    fn plane(self, x: f32, y: f32) -> (f32, f32, f32) {
        let [far, right, near, left] = self.0.map(|h| h as f32 * STEP);
        let (u, v) = (x / TILE, y / TILE);
        let (height, along_x, along_y) = if far == near {
            if u >= v {
                (far + (right - far) * u + (near - right) * v, right - far, near - right)
            } else {
                (far + (near - left) * u + (left - far) * v, near - left, left - far)
            }
        } else if u + v <= 1.0 {
            (far + (right - far) * u + (left - far) * v, right - far, left - far)
        } else {
            let height = near + (left - near) * (1.0 - u) + (right - near) * (1.0 - v);
            (height, near - left, near - right)
        };
        (height, along_x / TILE, along_y / TILE)
    }

    /// Height of the ground in units, at a place on the tile in units.
    pub fn height(self, x: f32, y: f32) -> f32 {
        self.plane(x, y).0
    }

    /// Which way the ground faces. Steeper than it is, or the light would hardly change.
    pub(crate) fn normal(self, x: f32, y: f32) -> V3 {
        let (_, along_x, along_y) = self.plane(x, y);
        let (x, y) = (-3.0 * along_x, -3.0 * along_y);
        let length = (x * x + y * y + 1.0).sqrt();
        [x / length, y / length, 1.0 / length]
    }

    /// The point of this tile that a pixel shows. The edges are compared on screen, where both tiles
    /// beside an edge calculate the same line, so there are no gaps and no overlaps.
    pub(crate) fn seen_at(self, px: i32, py: i32) -> Option<V3> {
        let [far, right, near, left] = self.0.map(|h| h as f32 * STEP);
        let (sx, sy) = (px as f32 + 0.5, py as f32 + 0.5);
        let (across, side) = (sx.abs(), if sx > 0.0 { right } else { left });
        if across >= TILE {
            return None;
        }
        let top = across / 2.0 - (far + (side - far) * across / TILE);
        let bottom = TILE - across / 2.0 - (near + (side - near) * across / TILE);
        if sy <= top || sy >= bottom {
            return None;
        }
        // Follow the ray up to the ground. The ground climbs at most half as fast as the ray.
        let start = pixel_on_ground(px, py);
        let (mut low, mut high) = (0.0, 256.0 * STEP);
        for _ in 0..24 {
            let middle = (low + high) / 2.0;
            let on = |v: f32| (v + middle).clamp(0.0, TILE);
            if self.height(on(start[0]), on(start[1])) > middle { low = middle } else { high = middle }
        }
        let on = |v: f32| (v + low).clamp(0.0, TILE - 0.01);
        Some([on(start[0]), on(start[1]), low])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn sloped_tiles_meet_without_gaps_or_overlaps() {
        // Bumpy land that never climbs more than one step between two corners.
        let corner = |x: i32, y: i32| ((x * 7 + y * 3) % 5 % 2 + (x + y) % 2 + 1) as u8;
        let steep =
            |x: i32, y: i32| (x - 2).unsigned_abs().min(3) as u8 + (y - 3).unsigned_abs().min(3) as u8;
        for height in [&steep as &dyn Fn(i32, i32) -> u8, &|x, y| corner(x, y).min(steep(x, y) + 1).min(1)] {
            let mut seen = HashMap::new();
            for (x, y) in (0..7).flat_map(|x| (0..7).map(move |y| (x, y))) {
                let slope = Slope([height(x, y), height(x + 1, y), height(x + 1, y + 1), height(x, y + 1)]);
                for (px, py) in (-32..32).flat_map(|px| (-60..34).map(move |py| (px, py))) {
                    if slope.seen_at(px, py).is_some() {
                        *seen.entry((px + (x - y) * 32, py + (x + y) * 16)).or_insert(0) += 1;
                    }
                }
            }
            assert!(seen.values().all(|n| *n == 1), "tiles overlap");
            for px in -200..200 {
                let column: Vec<i32> = seen.keys().filter(|p| p.0 == px).map(|p| p.1).collect();
                let (top, bottom) = (column.iter().min().unwrap(), column.iter().max().unwrap());
                assert_eq!((bottom - top + 1) as usize, column.len(), "gap in column {px}");
            }
        }
    }
}
