//! Bridges. Short ones are flat, longer ones rise: arches first, then suspension bridges.

use crate::TILE;
use crate::geometry::{Bounds, Solid};
use crate::render::{Scene, Sprite, canvas};
use crate::style::{Paint, Style};
use crate::terrain::RoadTile;

/// How far the deck climbs per tile, and how high it gets.
const CLIMB: f32 = 8.0;
const DECK_HEIGHT: f32 = 16.0;
const DECK_THICKNESS: f32 = 3.0;
const WATER: f32 = -5.0;

/// One tile of a bridge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BridgeTile {
    pub road: RoadTile,
    /// Runs along x. Otherwise along y.
    pub along_x: bool,
    /// Place on the bridge, counted in the direction of the axis, and its length in tiles.
    pub index: i32,
    pub length: i32,
}

#[derive(PartialEq)]
enum Kind {
    Flat,
    Arch,
    Suspension,
}

impl BridgeTile {
    fn kind(&self) -> Kind {
        match self.length {
            ..=2 => Kind::Flat,
            3..=6 => Kind::Arch,
            _ => Kind::Suspension,
        }
    }

    /// Height of the road, `t` tiles from the start of this tile.
    pub fn height(&self, t: f32) -> f32 {
        if self.kind() == Kind::Flat {
            return 0.0;
        }
        let u = self.index as f32 + t;
        (u.min(self.length as f32 - u) * CLIMB).clamp(0.0, DECK_HEIGHT)
    }

    /// Height of the arch or the main cable, `u` tiles from the start of the bridge.
    fn overhead(&self, u: f32) -> f32 {
        let length = self.length as f32;
        if self.kind() == Kind::Arch {
            let t = u / length;
            return DECK_HEIGHT.min(length / 2.0 * CLIMB) + 4.0 * t * (1.0 - t) * (8.0 + 4.0 * length)
                - 10.0 * (1.0 - 4.0 * t * (1.0 - t));
        }
        let (tower, top, low) = (1.5, DECK_HEIGHT + 34.0, DECK_HEIGHT + 7.0);
        let from_middle = (u - length / 2.0).abs();
        let reach = length / 2.0 - tower;
        if from_middle <= reach {
            low + (top - low) * (from_middle / reach).powi(2)
        } else {
            top - (top - 2.0) * (from_middle - reach) / tower
        }
    }
}

/// Draws one tile without the water below. `near` is the side towards the viewer, which has to be
/// drawn after the traffic. Everything else goes before it.
pub fn bridge(style: &Style, tile: BridgeTile, near: bool) -> Sprite {
    let stone = Paint::plain(style.land.bridge);
    let steel = Paint::plain(style.land.steel);
    let mut deck = stone.clone();
    deck.road = Some(tile.road);
    let (kind, mask) = (tile.kind(), tile.road.mask());
    let mut solids = Vec::new();

    let height = |t: f32| tile.height(t);

    if kind == Kind::Flat {
        // Pulled in on open sides, so the edge of the deck and the water below it can be seen.
        // Bits are north, east, south, west.
        let open = |bit: u8| if mask & bit == 0 { 3.0 } else { 0.0 };
        let (north, east, south, west) = (open(1), open(2), open(4), open(8));
        let (x0, x1, y0, y1) = (west, TILE - east, north, TILE - south);
        if !near {
            let low = (-DECK_THICKNESS, -DECK_THICKNESS);
            solids.push(Solid::bar(true, (x0, x1), (y0, y1), low, (0.0, 0.0), stone.clone(), deck));
            solids.push(Solid::bar(
                true,
                (12.0, 20.0),
                (8.0, 24.0),
                (WATER, WATER),
                low,
                stone.clone(),
                stone.clone(),
            ));
        }
        for (bit, along_x, ends, side, is_near) in [
            (1, true, (x0, x1), (y0, y0 + 1.5), false),
            (8, false, (y0, y1), (x0, x0 + 1.5), false),
            (4, true, (x0, x1), (y1 - 1.5, y1), true),
            (2, false, (y0, y1), (x1 - 1.5, x1), true),
        ] {
            if mask & bit == 0 && is_near == near {
                solids.push(Solid::bar(
                    along_x,
                    ends,
                    side,
                    (0.0, 0.0),
                    (3.5, 3.5),
                    stone.clone(),
                    stone.clone(),
                ));
            }
        }
        return draw(style, solids);
    }

    // A bar along the bridge, from `t0` to `t1`, whose underside and top may slope.
    let mut bar =
        |t0: f32, t1: f32, side: (f32, f32), low: (f32, f32), high: (f32, f32), wall: &Paint, top: &Paint| {
            solids.push(Solid::bar(
                tile.along_x,
                (t0 * TILE, t1 * TILE),
                side,
                low,
                high,
                wall.clone(),
                top.clone(),
            ));
        };

    let side = if near { (TILE - 3.0, TILE - 1.5) } else { (1.5, 3.0) };
    if !near {
        let (a, b) = (height(0.0), height(1.0));
        let under = (a - DECK_THICKNESS, b - DECK_THICKNESS);
        bar(0.0, 1.0, (1.0, TILE - 1.0), under, (a, b), &stone, &deck);
        if kind == Kind::Arch {
            // A pier under every tile that is not in the middle.
            let middle = (tile.index as f32 + 0.5 - tile.length as f32 / 2.0).abs() < 0.6;
            if !middle {
                let top = height(0.5) - DECK_THICKNESS;
                bar(0.42, 0.58, (5.0, TILE - 5.0), (WATER, WATER), (top, top), &stone, &stone);
            }
        }
    }
    // The rail follows the deck.
    let (a, b) = (height(0.0), height(1.0));
    bar(0.0, 1.0, side, (a, b), (a + 3.0, b + 3.0), &steel, &steel);

    // Arch or cable, in short straight pieces, with hangers down to the deck.
    const PIECES: i32 = 4;
    for piece in 0..PIECES {
        let (t0, t1) = (piece as f32 / PIECES as f32, (piece + 1) as f32 / PIECES as f32);
        let at = |t: f32| tile.overhead(tile.index as f32 + t);
        let thick = if kind == Kind::Arch { 3.0 } else { 1.6 };
        let (from, to) = (at(t0), at(t1));
        // Below the deck, an arch only shows where it leaves the water.
        let floor = |v: f32| v.max(WATER);
        bar(t0, t1, side, (floor(from - thick), floor(to - thick)), (floor(from), floor(to)), &steel, &steel);
        let (deck, line) = (height(t0), at(t0) - thick);
        if line > deck + 5.0 {
            bar(t0, t0 + 0.025, side, (deck, deck), (line, line), &steel, &steel);
        }
    }

    if kind == Kind::Suspension && (tile.index == 1 || tile.index == tile.length - 2) {
        let top = DECK_HEIGHT + 37.0;
        let leg = if near { (TILE - 5.0, TILE - 1.0) } else { (1.0, 5.0) };
        bar(0.43, 0.57, leg, (WATER, WATER), (top, top), &stone, &stone);
        if near {
            // Beams across the road, high enough for a bus.
            for low in [DECK_HEIGHT + 12.0, top - 5.0] {
                bar(0.45, 0.55, (5.0, TILE - 5.0), (low, low), (low + 4.0, low + 4.0), &stone, &stone);
            }
        } else {
            bar(0.4, 0.6, (1.0, TILE - 1.0), (WATER, WATER), (-1.0, -1.0), &stone, &stone);
        }
    }
    draw(style, solids)
}

fn draw(style: &Style, solids: Vec<Solid>) -> Sprite {
    let highest = |s: &Solid| {
        let Bounds { max, .. } = s.bounds;
        max[2]
    };
    let tallest = solids.iter().map(highest).fold(0.0, f32::max).ceil() as i32;
    let scene = Scene { solids, style, seed: 0 };
    canvas(-32, -tallest - 1, 32, 38, |px, py| scene.trace(px, py, |_, _| None).map(|hit| hit.color))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::RoadKind;

    #[test]
    fn decks_meet_the_land_and_each_other() {
        for length in 1..20 {
            let tile = |index| BridgeTile {
                road: RoadTile::new(RoadKind::Street, 10),
                along_x: true,
                index,
                length,
            };
            assert_eq!(tile(0).height(0.0), 0.0);
            assert_eq!(tile(length - 1).height(1.0), 0.0);
            for i in 1..length {
                assert_eq!(tile(i - 1).height(1.0), tile(i).height(0.0));
            }
        }
    }

    /// A deck level with the land must not be mistaken for ground and skipped.
    #[test]
    fn flat_decks_are_drawn() {
        let style = Style::parse(include_str!("../../../styles/classic.toml")).unwrap();
        let tile =
            BridgeTile { road: RoadTile::new(RoadKind::Street, 0), along_x: true, index: 0, length: 1 };
        let sprite = bridge(&style, tile, false);
        // The middle of the tile, 16 pixels below its top corner.
        let i = ((16 - sprite.top) * sprite.width - sprite.left) * 4 + 3;
        assert_eq!(sprite.pixels[i as usize], 255);
    }
}
