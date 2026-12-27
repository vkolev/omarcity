//! The region seen from far above: every city as a small model of itself.

use crate::game::zone_color;
use crate::store::Plot;
use omarcity_art::{Rgb, Sprite, Style};
use omarcity_sim::{City, Cover, Ground, Pos, REGION, noise_hash};

/// Cells along each side of a model. One cell is 4 × 2 pixels, like a tile seen from far away.
const CELLS: i32 = 96;
/// Empty cells between two cities.
const APART: i32 = 10;
/// Room above for towers, and below for the side of the land.
const ABOVE: i32 = 24;
const SIDE: i32 = 6;

/// Where the region lies on screen.
pub struct Layout {
    pub zoom: f32,
    /// The top corner.
    x: f32,
    y: f32,
}

impl Layout {
    /// In the middle of the screen below the bar, as large as fits.
    pub fn new(screen: (i32, i32), bar: i32) -> Self {
        let cells = (REGION * (CELLS + APART) - APART) as f32;
        let room = (screen.0 as f32, (screen.1 - bar) as f32);
        let fits = |zoom: &f32| cells * 4.0 * zoom <= room.0 && (cells * 2.0 + 30.0) * zoom <= room.1;
        let zoom = [3.0, 2.0, 1.0].into_iter().find(fits).unwrap_or(0.5);
        let top = bar as f32 + (room.1 - cells * 2.0 * zoom) / 2.0;
        Self { zoom, x: (room.0 / 2.0).round(), y: top.round() }
    }

    /// Screen position of a point of the region, in cells from the top corner of a city.
    pub fn at(&self, plot: Plot, x: f32, y: f32) -> (i32, i32) {
        let (x, y) = ((plot.0 * (CELLS + APART)) as f32 + x, (plot.1 * (CELLS + APART)) as f32 + y);
        ((self.x + (x - y) * 2.0 * self.zoom) as i32, (self.y + (x + y) * self.zoom) as i32)
    }

    /// Low on the land, because towns are mostly in the middle.
    pub fn label(&self, plot: Plot) -> (i32, i32) {
        self.at(plot, CELLS as f32 * 0.86, CELLS as f32 * 0.86)
    }

    pub fn plot_at(&self, point: (f32, f32)) -> Option<Plot> {
        let (x, y) = ((point.0 - self.x) / self.zoom, (point.1 - self.y) / self.zoom);
        let cell = (((y + x / 2.0) / 2.0).floor() as i32, ((y - x / 2.0) / 2.0).floor() as i32);
        let split = |v: i32| (v.div_euclid(CELLS + APART), v.rem_euclid(CELLS + APART));
        let ((px, x), (py, y)) = (split(cell.0), split(cell.1));
        let inside = x < CELLS && y < CELLS && (0..REGION).contains(&px) && (0..REGION).contains(&py);
        inside.then_some((px, py))
    }

    /// Both ends of the highway across the gap, from an exit of a city to the one beyond it.
    pub fn highway(&self, from: (&City, Pos), to: (&City, Pos)) -> Option<[(i32, i32); 2]> {
        let end = |(city, p): (&City, Pos)| {
            let cell = |v: i32, size: i32| (v as f32 + 0.5) * CELLS as f32 / size as f32;
            Some(self.at(city.plot()?, cell(p.x, city.width()), cell(p.y, city.height())))
        };
        Some([end(from)?, end(to)?])
    }
}

/// Paints a city, or empty land. Always the same size, so it can replace an older picture.
pub fn model(style: &Style, city: Option<&City>) -> Sprite {
    let (width, height) = (CELLS * 4, ABOVE + CELLS * 2 + SIDE);
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let mut dot = |x: i32, y: i32, Rgb(r, g, b): Rgb| {
        if (0..width).contains(&x) && (0..height).contains(&y) {
            let i = ((y * width + x) * 4) as usize;
            pixels[i..i + 4].copy_from_slice(&[r, g, b, 255]);
        }
    };
    for (cy, cx) in (0..CELLS).flat_map(|cy| (0..CELLS).map(move |cx| (cy, cx))) {
        let (left, top) = ((cx - cy) * 2 + width / 2 - 2, ABOVE + cx + cy);
        let (color, up) = city.map_or((style.land.grass, 0), |city| {
            let p = Pos::new(cx * city.width() / CELLS, cy * city.height() / CELLS);
            let ((color, up), height) = (cell(style, city, p), city.corner(p).unwrap_or(0) as i32);
            // Twice as high as it really is, or nobody would see it. Lighter towards the top.
            (if height > 0 { color.lit(1.0 + 0.025 * height as f32) } else { color }, up + height)
        });
        let below = if cx == CELLS - 1 || cy == CELLS - 1 { SIDE } else { 0 };
        for x in 0..4 {
            let shade = if x < 2 { 0.82 } else { 0.55 };
            for y in 0..2 + up + below {
                let tint = match y {
                    0 | 1 => color,
                    y if y < 2 + up => color.lit(shade),
                    _ => style.land.earth.lit(shade),
                };
                dot(left + x, top - up + y, tint);
            }
        }
    }
    Sprite { width, height, left: -width / 2, top: -ABOVE, pixels }
}

/// Color and height of one tile.
fn cell(style: &Style, city: &City, p: Pos) -> (Rgb, i32) {
    let land = &style.land;
    let Some(tile) = city.tile(p) else { return (land.grass, 0) };
    let roll = noise_hash(p.x, p.y, 0) % 4;
    match (tile.cover, tile.ground) {
        (Cover::Road(_), _) => (land.asphalt, 0),
        (Cover::Trees, _) => (land.grass.lit(0.7), 1 + roll as i32 / 2),
        (Cover::Empty, Ground::Water) => (land.water, 0),
        (Cover::Empty, _) => {
            let grass = land.grass.lit(0.96 + roll as f32 * 0.02);
            (tile.zone.map_or(grass, |zone| grass.mix(zone_color(style, zone), 0.25)), 0)
        }
        (Cover::Building(id), _) => city.building(id).map_or((land.earth, 0), |b| {
            let more = (b.seed % 3) as i32;
            let up = [2, 5 + more, 12 + 3 * more][b.level.clamp(1, 3) as usize - 1];
            let roof = match b.purpose {
                public if public.is_public() => style.interface.foreground,
                zone => zone_color(style, zone).mix(style.interface.foreground, 0.25),
            };
            (roof.lit(0.86 + (b.seed % 4) as f32 * 0.05), up)
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_city_under_the_mouse_is_the_one_drawn_there() {
        for screen in [(1366, 768), (800, 600), (3840, 2160)] {
            let layout = Layout::new(screen, 32);
            for plot in (0..REGION).flat_map(|x| (0..REGION).map(move |y| (x, y))) {
                for (x, y) in [(48.0, 48.0), (3.0, 3.0), (93.0, 93.0), (93.0, 3.0), (3.0, 93.0)] {
                    let (sx, sy) = layout.at(plot, x, y);
                    assert!((0..=screen.0).contains(&sx) && (32..=screen.1).contains(&sy));
                    assert_eq!(layout.plot_at((sx as f32, sy as f32)), Some(plot));
                }
                let (sx, sy) = layout.at(plot, 101.0, 48.0);
                assert_eq!(layout.plot_at((sx as f32, sy as f32)), None, "between two cities");
            }
        }
    }

    #[test]
    fn models_have_one_size_whatever_the_map() {
        let style = Style::parse(include_str!("../../../styles/classic.toml")).unwrap();
        let empty = model(&style, None);
        for city in [City::flat(1, 1), City::generate(96, 96, 4), City::flat(200, 30)] {
            let model = model(&style, Some(&city));
            assert_eq!((model.width, model.height, model.top), (empty.width, empty.height, empty.top));
        }
    }
}
