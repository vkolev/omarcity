//! A list of things to draw. Building it first keeps drawing apart from deciding what to draw,
//! and lets the same frame go to the window or to an image file.

use crate::atlas::{Atlas, Slot};
use omarcity_art::Rgb;
use raylib::prelude::*;

pub enum Item {
    /// The top corner of the sprite's tile goes at `x`, `y`.
    Sprite {
        slot: Slot,
        x: i32,
        y: i32,
        zoom: f32,
        tint: Color,
    },
    Fill {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        color: Color,
    },
    Text {
        text: String,
        x: i32,
        y: i32,
        color: Color,
    },
}

pub const TEXT: i32 = 20;

pub fn color(rgb: Rgb) -> Color {
    Color::new(rgb.0, rgb.1, rgb.2, 255)
}

pub fn faded(rgb: Rgb, alpha: u8) -> Color {
    Color::new(rgb.0, rgb.1, rgb.2, alpha)
}

pub fn paint(d: &mut impl RaylibDraw, atlas: &Atlas, background: Rgb, items: &[Item]) {
    d.clear_background(color(background));
    for item in items {
        match item {
            Item::Sprite { slot, x, y, zoom, tint } => {
                let (w, h) = (slot.width as f32, slot.height as f32);
                // At half zoom the sample points fall between pixels. A nudge makes the choice
                // of pixel the same everywhere, so no gaps open between tiles.
                let nudge = if *zoom < 1.0 { 0.25 } else { 0.0 };
                let source = Rectangle::new(slot.x as f32 + nudge, slot.y as f32 + nudge, w, h);
                let target = Rectangle::new(
                    *x as f32 + slot.left as f32 * zoom,
                    *y as f32 + slot.top as f32 * zoom,
                    w * zoom,
                    h * zoom,
                );
                let origin = Vector2::new(0.0, 0.0);
                d.draw_texture_pro(atlas.page(slot.page), source, target, origin, 0.0, *tint);
            }
            Item::Fill { x, y, width, height, color } => {
                d.draw_rectangle(*x, *y, *width, *height, *color);
            }
            Item::Text { text, x, y, color } => d.draw_text(text, *x, *y, TEXT, *color),
        }
    }
}
