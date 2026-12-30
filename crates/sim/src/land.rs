//! The height of the land, and changing it.
//!
//! Heights belong to corners, in steps. Corners beside each other differ by at most one step, so
//! there are slopes but never cliffs.

use crate::{City, Cover, Ground, NEIGHBOURS, Pos, Refused, footprint, smooth_noise};

/// In steps.
pub const HIGHEST: u8 = 15;
/// For moving one corner by one step.
const PRICE: i64 = 10;
/// For every corner of a lot and every step it lies below the building. Cheaper than moving the land,
/// because that pulls the land around along.
const FOUNDATION_PRICE: i64 = 10;
/// Highest foundation, in steps. Steeper lots cannot be built on.
const FOUNDATION: u8 = 2;
/// What a view is worth for each step of height, and the most it can be.
const VIEW: (f32, f32) = (0.025, 0.2);
/// The two corners at each side of a tile, in the order of `NEIGHBOURS`.
pub(crate) const SIDES: [(usize, usize); 4] = [(0, 1), (1, 2), (2, 3), (3, 0)];
/// Around the middle of a new map the land stays flat, in tiles, so there is a place to start.
const FLAT_MIDDLE: (f32, f32) = (17.0, 30.0);

/// A corner and the height it gets.
pub type Move = (Pos, u8);

impl City {
    /// Heights at the corners of a tile: the far one, right, near and left, as seen on screen.
    pub fn corners(&self, p: Pos) -> Option<[u8; 4]> {
        self.tile(p)?;
        let at = |dx, dy| self.corner(Pos::new(p.x + dx, p.y + dy));
        Some([at(0, 0)?, at(1, 0)?, at(1, 1)?, at(0, 1)?])
    }

    pub fn is_level(&self, p: Pos) -> bool {
        self.corners(p).is_some_and(|c| c.iter().all(|h| *h == c[0]))
    }

    /// Heights at the corners of what stands on a tile. Roads and buildings can lie above the land, on
    /// a foundation. Everything else follows the land.
    pub fn surface(&self, p: Pos) -> Option<[u8; 4]> {
        let corners = self.corners(p)?;
        Some(match self.tile(p)?.cover {
            Cover::Building(id) => match self.building(id) {
                Some(b) => [self.lot_level(b.origin, b.size).unwrap_or(corners[0]); 4],
                None => corners,
            },
            // Cut into the slope, at its lower edge.
            Cover::Road(_) if self.tunnel_at(p).is_some() => [corners.into_iter().min().unwrap_or(0); 4],
            Cover::Road(_) => self.road_surface(p, corners),
            Cover::Empty | Cover::Trees => corners,
        })
    }

    /// A road either climbs along one axis or lies level. Each side is as high as the higher of its two
    /// corners, so a straight road stays in one piece whatever the land does. Of these shapes a road
    /// takes the one that joins most of the roads around it.
    fn road_surface(&self, p: Pos, corners: [u8; 4]) -> [u8; 4] {
        if corners.iter().all(|h| *h == corners[0]) {
            return corners;
        }
        let [north, east, south, west] = SIDES.map(|(a, b)| corners[a].max(corners[b]));
        let joined = |shape: [u8; 4]| {
            let joins = |side: usize| {
                let ((a, b), (_, dx, dy)) = (SIDES[side], NEIGHBOURS[side]);
                let height = [north, east, south, west][side];
                shape[a] == height && shape[b] == height && self.is_road(Pos::new(p.x + dx, p.y + dy))
            };
            // Without a difference it rather follows the land.
            ((0..4).filter(|side| joins(*side)).count(), shape == corners)
        };
        let along_x = [west, east, east, west];
        let along_y = [north, north, south, south];
        let mut best = along_x;
        for shape in [along_y, [north.max(south); 4]] {
            if joined(shape) > joined(best) {
                best = shape;
            }
        }
        best
    }

    /// Which neighbours a road at `p` connects to, as a mask of the direction bits. Roads beside each
    /// other at different heights do not connect. At the entrance of a tunnel one of them is the other
    /// entrance, see `road_beyond`.
    pub fn road_mask(&self, p: Pos) -> u8 {
        let height = |p: Pos, side: usize| {
            // Hills enclose the entrance of a tunnel on all sides but one.
            let closed = self.inward(p).is_some_and(|inward| side != (inward + 2) % 4);
            let surface = self.surface(p).filter(|_| self.is_road(p) && !closed)?;
            let (a, b) = (surface[SIDES[side].0], surface[SIDES[side].1]);
            (a == b).then_some(a)
        };
        let joins = |side: usize| {
            let (_, dx, dy) = NEIGHBOURS[side];
            let theirs = height(Pos::new(p.x + dx, p.y + dy), (side + 2) % 4);
            theirs.is_some()
                // Before a road is built, its place counts as level.
                && theirs == if self.is_road(p) { height(p, side) } else { self.highest(p) }
        };
        let through = self.inward(p).map_or(0, |side| NEIGHBOURS[side].0);
        (0..4).filter(|side| joins(*side)).fold(through, |mask, side| mask | NEIGHBOURS[side].0)
    }

    fn highest(&self, p: Pos) -> Option<u8> {
        self.corners(p)?.into_iter().max()
    }

    /// How high a building on this lot stands: at its highest corner. `None` if the lot is too steep.
    pub fn lot_level(&self, origin: Pos, (width, depth): (i32, i32)) -> Option<u8> {
        let (mut low, mut high) = (u8::MAX, 0);
        for p in footprint(origin, (width + 1, depth + 1)) {
            let height = self.corner(p)?;
            (low, high) = (low.min(height), high.max(height));
        }
        (high - low.min(high) <= FOUNDATION).then_some(high)
    }

    pub(crate) fn foundation_cost(&self, origin: Pos, size: (i32, i32)) -> i64 {
        let Some(level) = self.lot_level(origin, size) else { return 0 };
        let corners = footprint(origin, (size.0 + 1, size.1 + 1)).filter_map(|p| self.corner(p));
        corners.map(|h| (level - h) as i64 * FOUNDATION_PRICE).sum()
    }

    /// How much more attractive a place is for homes because it lies high.
    pub fn view(&self, p: Pos) -> f32 {
        self.highest(p).map_or(0.0, |h| (h as f32 * VIEW.0).min(VIEW.1))
    }

    fn corner_index(&self, p: Pos) -> Option<usize> {
        let inside = p.x >= 0 && p.y >= 0 && p.x <= self.width && p.y <= self.height;
        inside.then(|| (p.y * (self.width + 1) + p.x) as usize)
    }

    /// What raising or lowering an area by one step would move, or why it cannot be done. Raising
    /// starts with the lowest corners and lowering with the highest, so repeating it makes the area
    /// level. The land around follows.
    pub fn shaping(&self, origin: Pos, size: (i32, i32), up: bool) -> Result<Vec<Move>, Refused> {
        if size.0 < 1 || size.1 < 1 {
            return Err(Refused::OutsideMap);
        }
        let far = Pos::new(origin.x + size.0 - 1, origin.y + size.1 - 1);
        if self.tile(origin).is_none() || self.tile(far).is_none() {
            return Err(Refused::OutsideMap);
        }
        let area = || footprint(origin, (size.0 + 1, size.1 + 1));
        let heights = area().filter_map(|p| self.corner(p));
        let from = if up { heights.min() } else { heights.max() }.ok_or(Refused::OutsideMap)?;
        if from == if up { HIGHEST } else { 0 } {
            return Err(Refused::Limit);
        }
        let to = if up { from + 1 } else { from - 1 };
        let mut land = self.corners.clone();
        let mut moved: Vec<Pos> = area().filter(|p| self.corner(*p) == Some(from)).collect();
        for p in &moved {
            land[self.corner_index(*p).expect("inside the map")] = to;
        }
        let mut next = 0;
        while let Some(&p) = moved.get(next) {
            next += 1;
            self.may_move(p)?;
            let height = land[self.corner_index(p).expect("inside the map")];
            for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                let beside = Pos::new(p.x + dx, p.y + dy);
                let Some(i) = self.corner_index(beside) else { continue };
                if up && land[i] + 1 < height {
                    land[i] = height - 1;
                } else if !up && land[i] > height + 1 {
                    land[i] = height + 1;
                } else {
                    continue;
                }
                moved.push(beside);
            }
        }
        let moves = moved.into_iter().map(|p| (p, land[self.corner_index(p).expect("inside the map")]));
        let moves: Vec<Move> = moves.collect();
        if !up && !moves.iter().all(|(p, height)| self.covers_tunnels(*p, *height)) {
            return Err(Refused::Held);
        }
        Ok(moves)
    }

    /// Whether nothing holds this corner in its place.
    fn may_move(&self, corner: Pos) -> Result<(), Refused> {
        for p in footprint(Pos::new(corner.x - 1, corner.y - 1), (2, 2)) {
            match self.tile(p) {
                Some(t) if t.ground == Ground::Water => return Err(Refused::Shore),
                Some(t) if matches!(t.cover, Cover::Road(_) | Cover::Building(_)) => {
                    return Err(Refused::Held);
                }
                _ => {}
            }
        }
        Ok(())
    }

    pub(crate) fn shaping_cost(moves: usize) -> i64 {
        PRICE * moves as i64
    }

    pub(crate) fn move_land(&mut self, moves: Vec<Move>) {
        self.stale = true;
        for (p, height) in moves {
            if let Some(i) = self.corner_index(p) {
                self.corners[i] = height;
            }
        }
    }

    /// Hills for a new map, once its water is in place.
    pub(crate) fn grow_hills(&mut self, seed: u32) {
        let middle = (self.width as f32 / 2.0, self.height as f32 / 2.0);
        for p in footprint(Pos::new(0, 0), (self.width + 1, self.height + 1)) {
            let (x, y) = (p.x as f32, p.y as f32);
            let away = (x - middle.0).abs().max((y - middle.1).abs());
            let share = ((away - FLAT_MIDDLE.0) / (FLAT_MIDDLE.1 - FLAT_MIDDLE.0)).clamp(0.0, 1.0);
            let hill = smooth_noise(x, y, 17.0, seed ^ 21) * 0.8 + smooth_noise(x, y, 7.0, seed ^ 22) * 0.2;
            // Cut off at the bottom, for wide valleys between the hills.
            let height = ((hill - 0.53) * 22.0 * share).clamp(0.0, HIGHEST as f32) as u8;
            let shore = self.may_move(p).is_err();
            let i = self.corner_index(p).expect("inside the map");
            self.corners[i] = if shore { 0 } else { height };
        }
        // Lower whatever is too steep, once in each direction.
        let (width, height) = (self.width + 1, self.height + 1);
        let all: Vec<Pos> = footprint(Pos::new(0, 0), (width, height)).collect();
        let mut lower = |p: Pos, sides: [(i32, i32); 2]| {
            let i = self.corner_index(p).expect("inside the map");
            for (dx, dy) in sides {
                if let Some(beside) = self.corner(Pos::new(p.x + dx, p.y + dy)) {
                    self.corners[i] = self.corners[i].min(beside + 1);
                }
            }
        };
        all.iter().for_each(|p| lower(*p, [(-1, 0), (0, -1)]));
        all.iter().rev().for_each(|p| lower(*p, [(1, 0), (0, 1)]));
    }

    /// Whether the heights follow all rules. Saves may have been edited.
    pub(crate) fn land_is_sound(&self) -> bool {
        let fits = |p: Pos| {
            let Some(height) = self.corner(p) else { return false };
            let beside = [Pos::new(p.x + 1, p.y), Pos::new(p.x, p.y + 1)];
            height <= HIGHEST
                && beside.iter().all(|q| self.corner(*q).is_none_or(|h| h.abs_diff(height) <= 1))
        };
        let stands = |p: Pos| {
            let (Some(tile), Some(corners)) = (self.tile(p), self.corners(p)) else { return false };
            tile.ground != Ground::Water || corners == [0; 4]
        };
        footprint(Pos::new(0, 0), (self.width + 1, self.height + 1)).all(fits)
            && footprint(Pos::new(0, 0), (self.width, self.height)).all(stands)
            && self.buildings().all(|b| self.lot_level(b.origin, b.size).is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Building, Command, EAST, Road, SOUTH, Use, WEST};

    fn shape(city: &mut City, x: i32, y: i32, size: (i32, i32), up: bool) -> Result<(), Refused> {
        city.apply(Command::Shape(Pos::new(x, y), size, up))
    }

    fn building(x: i32, y: i32, size: (i32, i32)) -> Command {
        let (recipe, origin) = ("a".into(), Pos::new(x, y));
        Command::Build(Building {
            recipe,
            origin,
            size,
            seed: 0,
            purpose: Use::Civic,
            level: 1,
            facing: None,
        })
    }

    #[test]
    fn raising_pulls_the_land_around_along_and_costs_every_corner() {
        let mut city = City::flat(20, 20);
        shape(&mut city, 10, 10, (1, 1), true).unwrap();
        assert_eq!(city.corners(Pos::new(10, 10)), Some([1; 4]));
        assert_eq!(city.corners(Pos::new(9, 10)), Some([0, 1, 1, 0]));
        let before = city.funds();
        // Four corners of the tile, and the eight around them.
        shape(&mut city, 10, 10, (1, 1), true).unwrap();
        assert_eq!(before - city.funds(), 12 * PRICE);
        assert_eq!(city.corner(Pos::new(8, 10)), Some(0));
        assert_eq!(city.corner(Pos::new(9, 10)), Some(1));
        assert!(city.land_is_sound());
    }

    #[test]
    fn what_goes_up_comes_down_and_repeating_makes_level() {
        let mut city = City::flat(20, 20);
        for _ in 0..5 {
            shape(&mut city, 9, 9, (2, 3), true).unwrap();
        }
        shape(&mut city, 5, 5, (1, 1), true).unwrap();
        while shape(&mut city, 4, 4, (12, 12), false).is_ok() {
            assert!(city.land_is_sound());
        }
        let area = footprint(Pos::new(4, 4), (12, 12));
        assert!(area.into_iter().all(|p| city.corners(p) == Some([0; 4])));
        assert_eq!(shape(&mut city, 4, 4, (1, 1), false), Err(Refused::Limit));
    }

    #[test]
    fn roads_buildings_and_shores_hold_the_land() {
        let mut city = City::flat(20, 20);
        city.apply(Command::Road(Road::Street, Pos::new(10, 10))).unwrap();
        city.apply(building(3, 3, (2, 2))).unwrap();
        city.tiles[15].ground = Ground::Water;
        let before = (city.corners.clone(), city.funds());
        assert_eq!(shape(&mut city, 11, 11, (1, 1), true), Err(Refused::Held));
        assert_eq!(shape(&mut city, 4, 5, (1, 1), true), Err(Refused::Held));
        assert_eq!(shape(&mut city, 14, 1, (1, 1), true), Err(Refused::Shore));
        assert_eq!(shape(&mut city, 19, 19, (2, 1), true), Err(Refused::OutsideMap));
        assert_eq!((city.corners.clone(), city.funds()), before);
        // The road is two corners away, so only the third step would have to move it.
        shape(&mut city, 12, 12, (1, 1), true).unwrap();
        shape(&mut city, 12, 12, (1, 1), true).unwrap();
        assert_eq!(shape(&mut city, 12, 12, (1, 1), true), Err(Refused::Held));
    }

    /// Every tile of a straight road joins the next one.
    fn in_one_piece(city: &City, from: Pos, (dx, dy): (i32, i32), length: i32) -> bool {
        let onward = if dx > 0 { EAST } else { SOUTH };
        (0..length - 1).all(|n| city.road_mask(Pos::new(from.x + n * dx, from.y + n * dy)) & onward != 0)
    }

    #[test]
    fn straight_roads_cross_every_hill_in_one_piece() {
        for seed in 0..10 {
            let map = City::generate(96, 96, seed);
            for line in 0..96 {
                for (from, way) in [(Pos::new(0, line), (1, 0)), (Pos::new(line, 0), (0, 1))] {
                    let mut city = map.clone();
                    city.set_funds(1_000_000);
                    for n in 0..96 {
                        city.apply(Command::Road(
                            Road::Street,
                            Pos::new(from.x + n * way.0, from.y + n * way.1),
                        ))
                        .unwrap();
                    }
                    assert!(in_one_piece(&city, from, way, 96), "seed {seed}, line {line}, {way:?}");
                }
            }
        }
    }

    #[test]
    fn nothing_lies_below_the_land_and_only_level_roads_have_side_streets() {
        let mut city = City::flat(20, 20);
        for _ in 0..3 {
            shape(&mut city, 8, 8, (4, 4), true).unwrap();
        }
        for n in 2..18 {
            city.apply(Command::Road(Road::Street, Pos::new(n, 9))).unwrap();
        }
        // The street climbs from 5 to 8, then it is level.
        assert_eq!(city.surface(Pos::new(6, 9)), Some([1, 2, 2, 1]));
        for x in [6, 9] {
            city.apply(Command::Road(Road::Street, Pos::new(x, 10))).unwrap();
        }
        assert_eq!(city.road_mask(Pos::new(6, 9)), EAST | WEST);
        assert_eq!(city.road_mask(Pos::new(9, 9)), EAST | WEST | SOUTH);
        // Along a hillside a road lies on a foundation.
        for y in 7..14 {
            // One of them is already there.
            let _ = city.apply(Command::Road(Road::Street, Pos::new(13, y)));
        }
        for p in footprint(Pos::new(0, 0), (20, 20)) {
            let (land, surface) = (city.corners(p).unwrap(), city.surface(p).unwrap());
            assert!((0..4).all(|i| surface[i] >= land[i]), "{p:?}");
        }
    }

    #[test]
    fn buildings_on_slopes_stand_level_and_cost_more() {
        let mut city = City::flat(20, 20);
        for _ in 0..3 {
            shape(&mut city, 8, 8, (4, 4), true).unwrap();
        }
        let flat = city.cost(&building(1, 1, (1, 1)));
        assert_eq!(city.cost(&building(7, 9, (1, 1))), flat + 2 * FOUNDATION_PRICE);
        city.apply(building(6, 9, (2, 1))).unwrap();
        assert_eq!(city.surface(Pos::new(6, 9)), Some([3; 4]));
        assert_eq!(city.surface(Pos::new(7, 9)), Some([3; 4]));
        assert_eq!(city.apply(building(12, 8, (3, 3))), Err(Refused::Sloped));
        city.apply(Command::Zone(Pos::new(12, 9), Use::Residential)).unwrap();
        assert!(city.land_is_sound());
        city.refresh();
        let (high, low) = (Pos::new(9, 9), Pos::new(1, 18));
        assert!(city.appeal(high, Use::Residential) > city.appeal(low, Use::Residential));
    }

    #[test]
    fn new_maps_have_hills_and_room_to_build() {
        let mut high = 0;
        for seed in 0..20 {
            let city = City::generate(96, 96, seed);
            assert!(city.land_is_sound(), "seed {seed}");
            let land = footprint(Pos::new(0, 0), (96, 96))
                .filter(|p| city.tile(*p).unwrap().ground == Ground::Grass);
            let (level, sloped): (Vec<Pos>, Vec<Pos>) = land.partition(|p| city.is_level(*p));
            let share = level.len() * 100 / (level.len() + sloped.len());
            let top = *city.corners.iter().max().unwrap();
            println!("seed {seed}: {share}% level, {top} high");
            assert!(share >= 60, "seed {seed} has only {share}% level land");
            assert!(footprint(Pos::new(33, 33), (30, 30)).all(|p| city.is_level(p)));
            high += (top >= 4) as i32;
        }
        assert!(high >= 15, "only {high} of 20 maps have real hills");
    }
}
