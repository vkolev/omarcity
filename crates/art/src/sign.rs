//! The sign over the road to a neighbouring city: a gantry across the road, made of solids in the sun.
//! The panel is light while the road waits for its other half, and turns the accent colour once linked.

use crate::TILE;
use crate::geometry::{Bounds, Solid};
use crate::render::{Scene, Sprite, canvas};
use crate::style::{Paint, Style};

const HIGH: f32 = 26.0;

/// The gantry over a road that runs along x when `along_x`, else along y. `near` selects the part in front of the traffic, which is all but the far post.
pub fn gantry(style: &Style, along_x: bool, linked: bool, near: bool) -> Sprite {
    let steel = Paint::plain(style.land.bridge.lit(0.8));
    let panel =
        Paint::plain(if linked { style.interface.accent } else { style.interface.foreground.lit(0.85) });
    let middle = TILE / 2.0;
    // Drawn for a road along x: the far post at low y, the near one at high y, the panel facing east.
    let far_post = ([middle - 1.0, 1.0, 0.0], [middle + 1.0, 3.0, HIGH], &steel);
    let near_post = ([middle - 1.0, TILE - 3.0, 0.0], [middle + 1.0, TILE - 1.0, HIGH], &steel);
    let beam = ([middle - 1.0, 1.0, HIGH - 2.0], [middle + 1.0, TILE - 1.0, HIGH], &steel);
    let board = ([middle + 1.0, 5.0, HIGH - 11.0], [middle + 2.5, TILE - 5.0, HIGH + 1.0], &panel);
    let parts = if near { vec![near_post, beam, board] } else { vec![far_post] };
    let turn = |[x, y, z]: [f32; 3]| if along_x { [x, y, z] } else { [y, x, z] };
    let solids = parts
        .into_iter()
        .map(|(min, max, paint)| {
            let (a, b) = (turn(min), turn(max));
            let bounds = Bounds {
                min: [a[0].min(b[0]), a[1].min(b[1]), a[2]],
                max: [a[0].max(b[0]), a[1].max(b[1]), b[2]],
            };
            Solid::cuboid(bounds, paint.clone(), paint.clone())
        })
        .collect();
    let scene = Scene { solids, style, seed: 0 };
    canvas(-32, -24, 32, 32, |px, py| scene.trace(px, py, |_, _| None).map(|hit| hit.color))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gantry_spans_the_road_both_ways_and_the_panel_shows_whether_it_is_linked() {
        let style = Style::parse(include_str!("../../../styles/classic.toml")).unwrap();
        for along_x in [true, false] {
            let (far, near) = (gantry(&style, along_x, false, false), gantry(&style, along_x, false, true));
            let drawn = |s: &Sprite| s.pixels.chunks(4).filter(|p| p[3] > 0).count();
            assert!(drawn(&far) > 20 && drawn(&near) > drawn(&far));
            assert_ne!(near.pixels, gantry(&style, along_x, true, true).pixels);
        }
    }
}
