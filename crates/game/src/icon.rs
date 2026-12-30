//! The icon of the game: a corner of a town, painted by the same code as every town. The installer
//! writes it to a file, so there is no image to keep in step with the art.

use crate::library::Library;
use crate::picture::Picture;
use omarcity_art::{self as art, Edge, RoadKind, RoadTile, Slope, Vehicle};
use omarcity_sim::{EAST, WEST};

/// Side of the icon in its own pixels. Larger ones repeat each pixel, so they stay sharp.
pub const SIDE: i32 = 128;
/// Where the top corner of the back tile goes.
const CORNER: (i32, i32) = (SIDE / 2, 54);

fn paint(library: &Library) -> Picture {
    let style = &library.styles["classic"];
    let mut picture = Picture::new(SIDE, SIDE);
    // The tallest one that fits, because no recipe promises a height.
    let office = (0..16)
        .map(|seed| art::render_building(&library.recipes["office"], style, seed, None))
        .filter(|slices| slices.iter().all(|s| s.sprite.top + CORNER.1 >= 2))
        .min_by_key(|slices| slices.iter().map(|s| s.sprite.top).min());
    let cottage = art::render_building(&library.recipes["cottage"], style, 3, None);
    for (slices, tile) in [(office.unwrap_or_default(), (0, 0)), (cottage, (1, 0))] {
        picture.put(&art::grass(style, 1, Slope::FLAT), tile, CORNER);
        slices.iter().for_each(|s| picture.put(&s.sprite, tile, CORNER));
    }
    for x in 0..2 {
        picture.put(
            &art::road(style, RoadTile::new(RoadKind::Street, EAST | WEST), x as u32, Slope::FLAT),
            (x, 1),
            CORNER,
        );
        picture.put(&art::edge(style, Edge::South, false, (0, 0)), (x, 1), CORNER);
    }
    for y in 0..2 {
        picture.put(&art::edge(style, Edge::East, false, (0, 0)), (1, y), CORNER);
    }
    // On the right side of the road, seen from the driver.
    picture.put(&art::vehicle(style, Vehicle::Car(0), 0), (1, 1), (CORNER.0 - 13, CORNER.1 + 14));
    picture
}

pub fn write(file: &str, size: i32) -> Result<(), String> {
    if !(SIDE..=1024).contains(&size) || size % SIDE != 0 {
        return Err(format!("the icon can be {SIDE}, {} or up to 1024 pixels large", SIDE * 2));
    }
    paint(&Library::built_in()).write(file, size / SIDE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_fills_its_square_and_is_clear_around_the_town() {
        let picture = paint(&Library::built_in());
        let solid = |x: i32, y: i32| picture.is_solid(x, y);
        let count = (0..SIDE * SIDE).filter(|i| solid(i % SIDE, i / SIDE)).count() as i32;
        assert!((SIDE * SIDE / 3..SIDE * SIDE * 4 / 5).contains(&count), "{count}");
        assert!(
            [(0, 0), (SIDE - 1, 0), (0, SIDE - 1), (SIDE - 1, SIDE - 1)].iter().all(|p| !solid(p.0, p.1))
        );
        assert!((0..SIDE).any(|x| solid(x, 8)), "something tall stands there");
    }
}
