//! The height of the land, and changing it.
//!
//! Heights belong to corners, in steps. Corners beside each other differ by at most one step, so
//! there are slopes but never cliffs.

use crate::{City, Cover, Ground, Pos, Refused, footprint, smooth_noise};

/// In steps.
pub const HIGHEST: u8 = 15;
/// For moving one corner by one step.
const PRICE: i64 = 10;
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
        Ok(moved.into_iter().map(|p| (p, land[self.corner_index(p).expect("inside the map")])).collect())
    }

    /// Whether nothing holds this corner in its place.
    fn may_move(&self, corner: Pos) -> Result<(), Refused> {
        for p in footprint(Pos::new(corner.x - 1, corner.y - 1), (2, 2)) {
            match self.tile(p) {
                Some(t) if t.ground == Ground::Water => return Err(Refused::Shore),
                Some(t) if matches!(t.cover, Cover::Road | Cover::Building(_)) => return Err(Refused::Held),
                _ => {}
            }
        }
        Ok(())
    }

    pub(crate) fn shaping_cost(moves: usize) -> i64 {
        PRICE * moves as i64
    }

    pub(crate) fn move_land(&mut self, moves: Vec<Move>) {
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
            match (tile.ground, tile.cover) {
                (Ground::Water, _) => corners == [0; 4],
                (_, Cover::Road | Cover::Building(_)) => self.is_level(p),
                _ => true,
            }
        };
        footprint(Pos::new(0, 0), (self.width + 1, self.height + 1)).all(fits)
            && footprint(Pos::new(0, 0), (self.width, self.height)).all(stands)
            // A building stands on one level, not on several.
            && self.buildings().all(|b| {
                footprint(b.origin, b.size).all(|p| self.corner(p) == self.corner(b.origin))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Building, Command, Use};

    fn shape(city: &mut City, x: i32, y: i32, size: (i32, i32), up: bool) -> Result<(), Refused> {
        city.apply(Command::Shape(Pos::new(x, y), size, up))
    }

    fn building(x: i32, y: i32, size: (i32, i32)) -> Command {
        let (recipe, origin) = ("a".into(), Pos::new(x, y));
        Command::Build(Building { recipe, origin, size, seed: 0, purpose: Use::Civic, level: 1 })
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
        city.apply(Command::Road(Pos::new(10, 10))).unwrap();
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

    #[test]
    fn only_level_land_is_built_on_at_any_height() {
        let mut city = City::flat(20, 20);
        shape(&mut city, 5, 5, (4, 4), true).unwrap();
        for command in [
            Command::Road(Pos::new(4, 6)),
            Command::Zone(Pos::new(4, 6), Use::Residential),
            building(4, 6, (2, 2)),
        ] {
            assert_eq!(city.apply(command), Err(Refused::Sloped));
        }
        city.apply(Command::Trees(Pos::new(4, 6))).unwrap();
        city.apply(Command::Road(Pos::new(5, 5))).unwrap();
        city.apply(building(6, 6, (3, 3))).unwrap();
        assert!(city.land_is_sound());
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
