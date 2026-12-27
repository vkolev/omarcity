//! A picture put together from sprites without a window, for the icon and the logo.

use omarcity_art::Sprite;
use raylib::prelude::*;

pub struct Picture {
    pub width: i32,
    pub height: i32,
    pixels: Vec<u8>,
}

impl Picture {
    /// Clear everywhere.
    pub fn new(width: i32, height: i32) -> Self {
        Self { width, height, pixels: vec![0; (width * height * 4) as usize] }
    }

    /// Puts a sprite on a tile. The top corner of the first tile is at `corner`.
    pub fn put(&mut self, sprite: &Sprite, tile: (i32, i32), corner: (i32, i32)) {
        let left = corner.0 + (tile.0 - tile.1) * 32 + sprite.left;
        let top = corner.1 + (tile.0 + tile.1) * 16 + sprite.top;
        for (i, pixel) in sprite.pixels.chunks(4).enumerate() {
            let (x, y) = (left + i as i32 % sprite.width, top + i as i32 / sprite.width);
            if pixel[3] > 0 && (0..self.width).contains(&x) && (0..self.height).contains(&y) {
                let at = self.at(x, y);
                self.pixels[at..at + 4].copy_from_slice(pixel);
            }
        }
    }

    pub fn into_pixels(self) -> Vec<u8> {
        self.pixels
    }

    fn at(&self, x: i32, y: i32) -> usize {
        ((y * self.width + x) * 4) as usize
    }

    #[cfg(test)]
    pub fn is_solid(&self, x: i32, y: i32) -> bool {
        self.pixels[self.at(x, y) + 3] == 255
    }

    /// Larger pictures repeat each pixel, so they stay sharp.
    pub fn write(&self, file: &str, scale: i32) -> Result<(), String> {
        // SAFETY: only sets a number. Without it raylib reports every file it writes.
        unsafe { raylib::ffi::SetTraceLogLevel(TraceLogLevel::LOG_WARNING as i32) };
        let (width, height) = (self.width * scale, self.height * scale);
        let mut image = Image::gen_image_color(width, height, Color::BLANK);
        for (x, y) in (0..height).flat_map(|y| (0..width).map(move |x| (x, y))) {
            let at = self.at(x / scale, y / scale);
            let [r, g, b, a] = self.pixels[at..at + 4] else { unreachable!("four bytes for each pixel") };
            image.draw_pixel(x, y, Color::new(r, g, b, a));
        }
        image.export_image(file);
        if std::path::Path::new(file).exists() { Ok(()) } else { Err(format!("could not write {file}")) }
    }
}
