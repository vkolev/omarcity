//! Where we look, and which tile is under the mouse.

use omarcity_art::STEP;
use omarcity_sim::{HIGHEST, Pos};

pub const ZOOMS: [f32; 5] = [0.5, 1.0, 2.0, 3.0, 4.0];

pub struct Camera {
    /// The point in the middle of the screen, in sprite pixels.
    pub x: f32,
    pub y: f32,
    zoom: usize,
}

/// Top corner of a tile, in sprite pixels.
pub fn tile_corner(p: Pos) -> (i32, i32) {
    ((p.x - p.y) * 32, (p.x + p.y) * 16)
}

impl Camera {
    pub fn looking_at(p: Pos) -> Self {
        let (x, y) = tile_corner(p);
        Self { x: x as f32, y: y as f32, zoom: 2 }
    }

    pub fn zoom(&self) -> f32 {
        ZOOMS[self.zoom]
    }

    pub fn set_zoom(&mut self, zoom: f32) {
        self.zoom = ZOOMS.iter().position(|z| *z >= zoom).unwrap_or(ZOOMS.len() - 1);
    }

    /// Screen position of sprite pixel 0, 0. Whole pixels, so the art never shimmers.
    fn origin(&self, screen: (i32, i32)) -> (f32, f32) {
        let zoom = self.zoom();
        let middle = (screen.0 as f32 / 2.0, screen.1 as f32 / 2.0);
        ((middle.0 - self.x * zoom).round(), (middle.1 - self.y * zoom).round())
    }

    /// Where the top corner of a tile lands on screen.
    pub fn to_screen(&self, p: Pos, screen: (i32, i32)) -> (i32, i32) {
        let ((x, y), (ox, oy), zoom) = (tile_corner(p), self.origin(screen), self.zoom());
        ((ox + x as f32 * zoom) as i32, (oy + y as f32 * zoom) as i32)
    }

    /// Where a point of the world lands on screen. In units, 32 per tile.
    pub fn point_to_screen(&self, point: (f32, f32), up: f32, screen: (i32, i32)) -> (i32, i32) {
        let ((ox, oy), zoom) = (self.origin(screen), self.zoom());
        let (x, y) = (point.0 - point.1, (point.0 + point.1) / 2.0 - up);
        ((ox + x * zoom).round() as i32, (oy + y * zoom).round() as i32)
    }

    /// The tile under a point on screen. It may lie outside the map. `height` tells how high the ground
    /// is at any point of the world, all in units. It may drop suddenly at a wall.
    pub fn tile_at(&self, point: (f32, f32), screen: (i32, i32), height: impl Fn(f32, f32) -> f32) -> Pos {
        let ((ox, oy), zoom) = (self.origin(screen), self.zoom());
        let (x, y) = ((point.0 - ox) / zoom, (point.1 - oy) / zoom);
        let (x, y) = (y + x / 2.0, y - x / 2.0);
        // Everything along the line of sight shows at this point. Find where it meets the ground.
        // From the viewer inwards, because a wall can hide what is behind it.
        let hidden = |up: f32| height(x + up, y + up) >= up;
        let steps = (HIGHEST as f32 * STEP / 2.0) as i32;
        let mut low = (0..=steps).rev().map(|n| n as f32 * 2.0).find(|up| hidden(*up)).unwrap_or(0.0);
        let mut high = low + 2.0;
        for _ in 0..10 {
            let middle = (low + high) / 2.0;
            if height(x + middle, y + middle) > middle { low = middle } else { high = middle }
        }
        // Flat land at the bottom has to be exact.
        let up = if low == 0.0 { 0.0 } else { high };
        Pos::new(((x + up) / 32.0).floor() as i32, ((y + up) / 32.0).floor() as i32)
    }

    /// Moves by a distance in screen pixels.
    pub fn pan(&mut self, dx: f32, dy: f32, map: (i32, i32)) {
        self.x = (self.x + dx / self.zoom()).clamp(-32.0 * map.1 as f32, 32.0 * map.0 as f32);
        self.y = (self.y + dy / self.zoom()).clamp(0.0, 16.0 * (map.0 + map.1) as f32);
    }

    /// Zooms in or out one step, keeping the point under the mouse where it is.
    pub fn step_zoom(&mut self, inwards: bool, point: (f32, f32), screen: (i32, i32)) {
        let from_middle = (point.0 - screen.0 as f32 / 2.0, point.1 - screen.1 as f32 / 2.0);
        let before = self.zoom();
        self.zoom = if inwards { (self.zoom + 1).min(ZOOMS.len() - 1) } else { self.zoom.saturating_sub(1) };
        let change = 1.0 / before - 1.0 / self.zoom();
        self.x += from_middle.0 * change;
        self.y += from_middle.1 * change;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tile_under_the_mouse_is_the_tile_drawn_there() {
        let screen = (1366, 768);
        let mut camera = Camera::looking_at(Pos::new(20, 31));
        for zoom in ZOOMS {
            camera.set_zoom(zoom);
            for p in [Pos::new(20, 31), Pos::new(0, 0), Pos::new(63, 5), Pos::new(-3, 7)] {
                let (x, y) = camera.to_screen(p, screen);
                // The middle of the diamond, then just inside its left and right corners.
                for (dx, dy) in [(0.0, 16.0), (-29.0, 16.0), (29.0, 16.0), (0.0, 2.0), (0.0, 30.0)] {
                    let point = (x as f32 + dx * zoom, y as f32 + dy * zoom);
                    assert_eq!(camera.tile_at(point, screen, |_, _| 0.0), p, "zoom {zoom}");
                }
            }
        }
    }

    #[test]
    fn zooming_keeps_the_point_under_the_mouse() {
        let screen = (1366, 768);
        let mut camera = Camera::looking_at(Pos::new(20, 20));
        let mouse = (1000.0, 200.0);
        let before = camera.tile_at(mouse, screen, |_, _| 0.0);
        camera.step_zoom(true, mouse, screen);
        assert_eq!(camera.tile_at(mouse, screen, |_, _| 0.0), before);
        camera.step_zoom(false, mouse, screen);
        camera.step_zoom(false, mouse, screen);
        assert_eq!(camera.tile_at(mouse, screen, |_, _| 0.0), before);
    }
}
