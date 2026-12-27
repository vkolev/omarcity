//! Fire and smoke on a burning building, in a few frames.

use crate::render::{Sprite, canvas};
use crate::style::Style;

pub const FLAME_FRAMES: u32 = 4;
const HEIGHT: f32 = 26.0;

/// The bottom of the flame is at 0, 0.
pub fn flame(style: &Style, frame: u32) -> Sprite {
    let time = frame as f32 * std::f32::consts::TAU / FLAME_FRAMES as f32;
    canvas(-16, -64, 16, 4, |px, py| {
        let (x, up) = (px as f32 + 0.5, 2.0 - py as f32);
        // Three tongues, the middle one highest, each swaying on its own.
        let tongue = |(middle, size, late): (f32, f32, f32)| {
            let height = HEIGHT * size * (1.0 + 0.12 * (time + late).sin());
            let t = up / height;
            if !(0.0..1.0).contains(&t) {
                return 0.0;
            }
            let sway = 2.5 * t * (time + late + t * 4.0).sin();
            let half = 7.0 * size * (1.0 - t).powf(0.8) * (0.6 + 1.6 * t).min(1.0);
            (1.0 - (x - middle - sway).abs() / half.max(0.1)).max(0.0) * (1.1 - 0.7 * t)
        };
        let heat = [(0.0, 1.0, 0.0), (-6.5, 0.6, 2.0), (6.5, 0.7, 4.0)].map(tongue);
        let heat = heat.into_iter().fold(0.0, f32::max);
        if heat > 0.0 {
            return Some(match heat {
                h if h > 0.62 => style.vehicles.headlight,
                h if h > 0.3 => style.vehicles.bus,
                _ => style.vehicles.fire,
            });
        }
        // Puffs that rise and grow. Every other pixel, so they look thin.
        let puff = (0..3).any(|n| {
            let age = (n as f32 + frame as f32 / FLAME_FRAMES as f32) / 3.0;
            let (y, radius) = (HEIGHT + 34.0 * age, 3.5 + 6.0 * age);
            let drift = 6.0 * age + 2.0 * (n as f32 * 2.0).sin();
            (x - drift).powi(2) + (up - y).powi(2) < radius * radius
        });
        (puff && (px + py).rem_euclid(2) == 0).then(|| style.vehicles.shadow.lit(1.6))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flames_move() {
        let style = Style::parse(include_str!("../../../styles/classic.toml")).unwrap();
        let frames: Vec<Sprite> = (0..FLAME_FRAMES).map(|n| flame(&style, n)).collect();
        for (i, frame) in frames.iter().enumerate() {
            assert!(frame.width > 10 && frame.height > 30);
            assert!(frames[..i].iter().all(|other| other != frame));
        }
    }
}
