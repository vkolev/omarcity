//! Draws solids into pixel sprites by sending one ray through every pixel.

use crate::facing::Facing;
use crate::geometry::{Solid, V3, along, dot};
use crate::recipe::Recipe;
use crate::style::{Paint, Rgb, Style, Texture, WindowPattern};
use crate::terrain::road_surface;
use crate::{TILE, speckle};

/// Towards the viewer. Every point along this line lands on the same pixel.
const VIEW: V3 = [1.0, 1.0, 1.0];
/// Towards the sun, which stands to the left of the viewer.
const SUN: V3 = [-0.45, 0.42, 0.79];

/// RGBA pixels, plus where they go relative to the top corner of the tile's diamond.
#[derive(Clone, Debug, PartialEq)]
pub struct Sprite {
    pub width: i32,
    pub height: i32,
    pub left: i32,
    pub top: i32,
    pub pixels: Vec<u8>,
}

/// The part of a building that stands on one tile of its lot.
#[derive(Clone, Debug, PartialEq)]
pub struct TileSprite {
    pub x: i32,
    pub y: i32,
    pub sprite: Sprite,
}

/// Where the ray through a pixel crosses `z = 0`.
pub fn pixel_on_ground(px: i32, py: i32) -> V3 {
    let (sx, sy) = (px as f32 + 0.5, py as f32 + 0.5);
    [sy + sx / 2.0, sy - sx / 2.0, 0.0]
}

/// Runs `color` for every pixel of a canvas and trims the empty edges.
///
/// Sprites start on even pixels and have even sizes, so that at half zoom every sprite drops the
/// same pixels and neighbouring tiles still meet.
pub fn canvas(
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    mut color: impl FnMut(i32, i32) -> Option<Rgb>,
) -> Sprite {
    let even = |v: i32| v.div_euclid(2) * 2;
    let (left, top, right, bottom) = (even(left), even(top), even(right + 1), even(bottom + 1));
    let (width, height) = ((right - left).max(2), (bottom - top).max(2));
    let mut pixels = vec![0; (width * height * 4) as usize];
    let (mut x0, mut y0, mut x1, mut y1) = (width, height, 0, 0);
    for y in 0..height {
        for x in 0..width {
            if let Some(Rgb(r, g, b)) = color(x + left, y + top) {
                let i = ((y * width + x) * 4) as usize;
                pixels[i..i + 4].copy_from_slice(&[r, g, b, 255]);
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            }
        }
    }
    if x0 >= x1 {
        return Sprite { width: 2, height: 2, left, top, pixels: vec![0; 16] };
    }
    let (x0, y0, x1, y1) = (even(x0), even(y0), even(x1 + 1), even(y1 + 1));
    let mut trimmed = Vec::with_capacity(((x1 - x0) * (y1 - y0) * 4) as usize);
    for y in y0..y1 {
        let row = (y * width) as usize;
        trimmed.extend_from_slice(&pixels[(row + x0 as usize) * 4..(row + x1 as usize) * 4]);
    }
    Sprite { width: x1 - x0, height: y1 - y0, left: left + x0, top: top + y0, pixels: trimmed }
}

/// What a ray hit.
#[derive(Clone, Copy)]
pub struct Hit {
    pub color: Rgb,
    pub point: V3,
    /// Larger is closer to the viewer.
    pub depth: f32,
    /// Which solid, or `None` for the ground.
    pub solid: Option<usize>,
    pub flat: bool,
}

pub struct Scene<'a> {
    pub solids: Vec<Solid>,
    pub style: &'a Style,
    pub seed: u32,
}

impl Scene<'_> {
    /// Traces one pixel. `ground` colours the ground and decides where it ends.
    pub fn trace(&self, px: i32, py: i32, ground: impl Fn(f32, f32) -> Option<Rgb>) -> Option<Hit> {
        let start = pixel_on_ground(px, py);
        self.trace_on(px, py, || Some((ground(start[0], start[1])?, start, [0.0, 0.0, 1.0])))
    }

    /// The same for ground that is not flat: its color, the point the pixel shows, and which way it
    /// faces there.
    pub fn trace_on(&self, px: i32, py: i32, ground: impl Fn() -> Option<(Rgb, V3, V3)>) -> Option<Hit> {
        let start = pixel_on_ground(px, py);
        let nearest = self
            .solids
            .iter()
            .enumerate()
            .filter_map(|(i, solid)| solid.span(start, VIEW).map(|span| (i, span)))
            .max_by(|a, b| a.1.far.total_cmp(&b.1.far));

        if let Some((i, span)) = nearest {
            let point = along(start, VIEW, span.far);
            let solid = &self.solids[i];
            let flat = span.normal[2] > 0.95 && point[2] > solid.bounds.max[2] - 0.05;
            let paint = if span.normal[2] > 0.05 { &solid.top } else { &solid.wall };
            let color = self.surface(paint, solid, point, span.normal, (px, py));
            let light = self.light(point, span.normal);
            return Some(Hit { color: color.lit(light), point, depth: span.far, solid: Some(i), flat });
        }
        let (color, point, normal) = ground()?;
        let light = self.light(point, normal);
        Some(Hit { color: color.lit(light), point, depth: point[2], solid: None, flat: true })
    }

    fn light(&self, point: V3, normal: V3) -> f32 {
        let facing = dot(normal, SUN).max(0.0);
        let start = along(point, normal, 0.05);
        let shaded = facing > 0.0
            && self.solids.iter().any(|s| s.span(start, SUN).is_some_and(|span| span.far > 0.02));
        let sun = if shaded { facing * 0.22 } else { facing };
        // A few clear steps look like pixel art. Smooth gradients do not.
        let light = 0.56 + 0.08 * normal[2].max(0.0) + 0.46 * sun;
        (light * 14.0).round() / 14.0
    }

    /// The colour of a surface before lighting.
    fn surface(&self, paint: &Paint, solid: &Solid, p: V3, normal: V3, pixel: (i32, i32)) -> Rgb {
        let b = solid.bounds;
        let up = p[2] - b.min[2];
        let flat = normal[2] > 0.95;
        if let Some(tile) = paint.road.filter(|_| normal[2] > 0.5) {
            return road_surface(self.style, tile, p[0], p[1], pixel);
        }
        if flat && paint.rim {
            let edge = [p[0] - b.min[0], b.max[0] - p[0], p[1] - b.min[1], b.max[1] - p[1]];
            let edge = edge.into_iter().fold(f32::MAX, f32::min);
            if edge < 1.5 {
                return paint.color.lit(1.12);
            }
            // The rim shades the roof along the two sides nearest the sun.
            let shade = (p[0] - b.min[0]).min(b.max[1] - p[1]) < 3.0;
            return textured(paint, p[0], p[1], pixel, self.seed).lit(if shade { 0.72 } else { 0.92 });
        }
        if normal[2].abs() > 0.05 {
            // Roof rows follow the height, so they run level on every slope.
            let across = if normal[0].abs() > normal[1].abs() { p[1] } else { p[0] };
            let row = if flat { p[1] } else { up };
            return textured(paint, across, row, pixel, self.seed);
        }
        // Straight walls: `across` runs left to right as seen by the viewer.
        let left_wall = normal[1] > 0.99;
        let right_wall = normal[0] > 0.99;
        let base = textured(paint, if left_wall { p[0] } else { p[1] }, up, pixel, self.seed);
        if !(left_wall || right_wall) {
            return base;
        }
        let (across, width) = if left_wall {
            (p[0] - b.min[0], b.max[0] - b.min[0])
        } else {
            (b.max[1] - p[1], b.max[1] - b.min[1])
        };
        let side = if left_wall { 0 } else { 7919 };
        let door = paint.door.is_some_and(|wall| wall.is_normal(normal));
        self.openings(paint, base, across, width, up, b.max[2] - b.min[2], b.min[2], side, door)
    }

    #[allow(clippy::too_many_arguments)]
    fn openings(
        &self,
        paint: &Paint,
        wall: Rgb,
        across: f32,
        width: f32,
        up: f32,
        height: f32,
        base: f32,
        side: i32,
        door: bool,
    ) -> Rgb {
        let windows = &self.style.windows;
        let floor_height = self.style.floor;
        if door {
            let from_middle = (across - width / 2.0).abs();
            if up < 6.0 && from_middle < 2.0 {
                return windows.door;
            }
            if up < 7.0 && from_middle < 3.0 {
                return windows.frame;
            }
        }
        let floor = (up / floor_height).floor();
        let level = up - floor * floor_height;
        let top_floor_fits = (floor + 1.0) * floor_height <= height + 0.5;
        let glass = |column: f32| {
            let roll = speckle(column as i32 + side, floor as i32 + base as i32 * 31, self.seed);
            windows.glass[(roll * windows.glass.len() as f32) as usize % windows.glass.len()]
        };
        // Evenly spaced openings, centred on the wall: column number and place within it.
        let column = |pitch: f32, open: f32| {
            let count = ((width - 1.0) / pitch).floor().max(1.0);
            let start = ((width - count * pitch) / 2.0).round();
            let column = ((across - start) / pitch).floor();
            let place = across - start - column * pitch - ((pitch - open) / 2.0).floor();
            (column >= 0.0 && column < count && place >= 0.0 && place < open).then_some(column)
        };
        let grid = |pitch: f32, open: f32| {
            let in_row = level >= 2.0 && level < floor_height - 2.0 && top_floor_fits;
            let sill = (1.0..2.0).contains(&level) && top_floor_fits;
            match column(pitch, open) {
                Some(c) if in_row => glass(c),
                Some(_) if sill => wall.lit(1.15),
                _ => wall,
            }
        };
        match paint.windows {
            WindowPattern::None => wall,
            WindowPattern::Grid => grid(5.0, 3.0),
            WindowPattern::Sparse => grid(8.0, 3.0),
            WindowPattern::Bands => {
                let inside = across >= 1.0 && across < width - 1.0;
                if inside && level >= 3.0 && level < floor_height - 1.0 && top_floor_fits {
                    let pane = (across / 4.0).floor();
                    if (across - pane * 4.0) < 1.0 { glass(pane).lit(0.8) } else { glass(pane) }
                } else {
                    wall
                }
            }
            WindowPattern::Tall => match column(4.0, 2.0) {
                Some(c) if up >= 3.0 && up < height - 3.0 => {
                    if level < 1.0 {
                        glass(c).lit(0.75)
                    } else {
                        glass(c)
                    }
                }
                _ => wall,
            },
            WindowPattern::Shopfront if floor == 0.0 => {
                let inside = across >= 2.0 && across < width - 2.0;
                if level >= floor_height - 2.0 {
                    // An awning in the accent colour, striped.
                    let accent = self.style.paint("accent", self.seed).map_or(wall, |p| p.color);
                    if (across / 2.0).floor() as i32 % 2 == 0 { accent } else { accent.lit(1.45) }
                } else if inside && level >= 1.0 {
                    let pane = (across / 6.0).floor();
                    if across - pane * 6.0 < 1.0 { windows.frame } else { glass(pane).lit(1.12) }
                } else {
                    wall
                }
            }
            WindowPattern::Shopfront => grid(5.0, 3.0),
        }
    }
}

/// Texture coordinates run along the surface (`u`) and up it (`v`).
pub fn textured(paint: &Paint, u: f32, v: f32, pixel: (i32, i32), seed: u32) -> Rgb {
    let every = |value: f32, step: f32| value.rem_euclid(step) < 1.0;
    let grain = speckle(pixel.0, pixel.1, seed);
    let light = match paint.texture {
        Texture::Plain => 1.0,
        Texture::Bricks => {
            let row = (v / 2.0).floor();
            let brick = ((u + row * 2.0) / 4.0).floor();
            0.93 + 0.12 * speckle(brick as i32, row as i32, seed)
        }
        Texture::Planks => {
            if every(v, 3.0) {
                0.88
            } else {
                1.0
            }
        }
        Texture::Tiles => {
            let row = (v / 3.0).floor();
            let tile = ((u + row * 1.5) / 3.0).floor();
            if every(v, 3.0) { 0.86 } else { 0.96 + 0.08 * speckle(tile as i32, row as i32, seed) }
        }
        Texture::Ribs => {
            if every(u, 3.0) {
                0.88
            } else {
                1.0
            }
        }
        Texture::Slabs => {
            if every(u, 8.0) || every(v, 8.0) {
                0.93
            } else {
                1.0
            }
        }
        Texture::Leaves => match grain {
            g if g < 0.18 => 0.82,
            g if g > 0.86 => 1.14,
            _ => 1.0,
        },
        Texture::Grass => match grain {
            g if g < 0.07 => 0.93,
            g if g > 0.95 => 1.07,
            _ => 1.0,
        },
        Texture::Gravel => 0.92 + 0.14 * grain,
        Texture::Glass => {
            let pane = speckle((u / 4.0).floor() as i32, (v / 4.0).floor() as i32, seed);
            if every(u, 4.0) {
                0.84
            } else if every(v, 4.0) {
                0.76
            } else {
                0.95 + 0.17 * pane
            }
        }
    };
    paint.color.lit(light)
}

/// Draws one variation of a building, cut into one sprite per tile of its lot.
///
/// Because every tile only holds the pixels that really stand on it, drawing tiles from back to
/// front is always correct, whatever the size of the building.
/// With a facing, its front looks that way, and a lot that is not square turns with it.
pub fn render_building(recipe: &Recipe, style: &Style, seed: u32, facing: Option<Facing>) -> Vec<TileSprite> {
    let (solids, size) = recipe.assemble_facing(style, seed, facing);
    let scene = Scene { solids, style, seed };
    let (wide, deep) = (size[0] as f32 * TILE, size[1] as f32 * TILE);
    let tallest = scene.solids.iter().map(|s| s.bounds.max[2]).fold(0.0, f32::max);
    let (left, right) = (-deep as i32, wide as i32);
    let (top, bottom) = (-tallest.ceil() as i32 - 1, ((wide + deep) / 2.0) as i32);
    let width = (right - left) as usize;

    let lot = style.paint(recipe.ground(), seed).expect("checked by Recipe::parse");
    let mut hits = Vec::with_capacity(width * (bottom - top) as usize);
    for py in top..bottom {
        for px in left..right {
            hits.push(scene.trace(px, py, |x, y| {
                let inside = x >= 0.0 && y >= 0.0 && x < wide && y < deep;
                inside.then(|| textured(&lot, x, y, (px, py), 0))
            }));
        }
    }
    highlight_edges(&mut hits, width);

    let mut sprites = Vec::new();
    for y in 0..size[1] {
        for x in 0..size[0] {
            let (shift_x, shift_y) = ((x - y) * 32, (x + y) * 16);
            let sprite =
                canvas(left - shift_x, top - shift_y, right - shift_x, bottom - shift_y, |px, py| {
                    let (col, row) = (px + shift_x - left, py + shift_y - top);
                    if col < 0 || row < 0 || col >= right - left || row >= bottom - top {
                        return None;
                    }
                    let hit = hits[row as usize * width + col as usize]?;
                    let tile = |v: f32, count: i32| (((v - 0.01) / TILE).floor() as i32).clamp(0, count - 1);
                    let here = (tile(hit.point[0], size[0]), tile(hit.point[1], size[1]));
                    (here == (x, y)).then_some(hit.color)
                });
            sprites.push(TileSprite { x, y, sprite });
        }
    }
    sprites
}

/// Catches light on the front edges of roofs, and separates things that overlap.
fn highlight_edges(hits: &mut [Option<Hit>], width: usize) {
    let before: Vec<_> = hits.iter().map(|h| h.map(|h| (h.solid, h.flat, h.depth))).collect();
    for (i, hit) in hits.iter_mut().enumerate() {
        let Some(hit) = hit.as_mut().filter(|h| h.solid.is_some()) else { continue };
        let below = before.get(i + width).copied().flatten();
        let right = if i % width + 1 < width { before[i + 1] } else { None };
        if hit.flat && below.is_some_and(|(solid, flat, _)| solid == hit.solid && !flat) {
            hit.color = hit.color.lit(1.16);
        } else if !hit.flat && right.is_none_or(|(_, _, depth)| depth < hit.depth - 7.0) {
            hit.color = hit.color.lit(0.86);
        }
    }
}
