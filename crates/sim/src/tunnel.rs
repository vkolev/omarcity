//! Tunnels: straight, level roads through a hill. Only the two entrances are tiles with a road. What
//! lies between them belongs to the hill, and anything can stand above it.

use crate::land::SIDES;
use crate::{City, Cover, NEIGHBOURS, Pos, Refused, Road};

/// In tiles, with both entrances.
pub const LONGEST_TUNNEL: i32 = 20;
/// For each tile. Dearer than a bridge.
const PRICE: i64 = 80;
/// Each month for each tile below the hill.
pub(crate) const UPKEEP: f32 = 2.0;

/// The tiles of the two entrances. They lie in one row or one column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tunnel {
    pub from: Pos,
    pub to: Pos,
}

impl Tunnel {
    /// In tiles, with both entrances.
    pub fn length(&self) -> i32 {
        (self.to.x - self.from.x).abs() + (self.to.y - self.from.y).abs() + 1
    }

    pub fn tiles(&self) -> impl Iterator<Item = Pos> + use<> {
        let (from, way) = (self.from, (self.to.x - self.from.x, self.to.y - self.from.y));
        (0..self.length()).map(move |n| Pos::new(from.x + n * way.0.signum(), from.y + n * way.1.signum()))
    }
}

fn beside(p: Pos, side: usize) -> Pos {
    Pos::new(p.x + NEIGHBOURS[side].1, p.y + NEIGHBOURS[side].2)
}

impl City {
    pub fn tunnels(&self) -> &[Tunnel] {
        &self.tunnels
    }

    /// The tunnel with an entrance on this tile.
    pub fn tunnel_at(&self, p: Pos) -> Option<Tunnel> {
        self.tunnels.iter().copied().find(|t| t.from == p || t.to == p)
    }

    /// The side on which an entrance leads into the hill, counted like `NEIGHBOURS`.
    pub fn inward(&self, p: Pos) -> Option<usize> {
        let t = self.tunnel_at(p)?;
        let other = if t.from == p { t.to } else { t.from };
        let way = ((other.x - p.x).signum(), (other.y - p.y).signum());
        NEIGHBOURS.iter().position(|(_, dx, dy)| (*dx, *dy) == way)
    }

    /// The next tile of a road on this side, which is far away at the entrance of a tunnel.
    pub fn road_beyond(&self, p: Pos, side: usize) -> Pos {
        match self.tunnel_at(p) {
            Some(t) if self.inward(p) == Some(side) => {
                if t.from == p {
                    t.to
                } else {
                    t.from
                }
            }
            _ => beside(p, side),
        }
    }

    /// Both corners at one side of a tile, if they are equally high.
    fn side_height(&self, p: Pos, side: usize) -> Option<u8> {
        let corners = self.corners(p)?;
        let (a, b) = (corners[SIDES[side].0], corners[SIDES[side].1]);
        (a == b).then_some(a)
    }

    /// The way through the hill from a slope that climbs straight ahead, to the first slope on the
    /// other side that comes down to the same height. Looks only at the land.
    pub fn way_through(&self, from: Pos) -> Result<Tunnel, Refused> {
        self.tile(from).ok_or(Refused::OutsideMap)?;
        let climbs = |side: &usize| {
            let (front, back) = (self.side_height(from, (side + 2) % 4), self.side_height(from, *side));
            front.zip(back).is_some_and(|(front, back)| back == front + 1)
        };
        let side = (0..4).find(climbs).ok_or(Refused::NoSlope)?;
        let level = self.side_height(from, (side + 2) % 4).ok_or(Refused::NoSlope)?;
        let mut to = from;
        for _ in 1..LONGEST_TUNNEL {
            to = beside(to, side);
            let corners = self.corners(to).ok_or(Refused::NoWayOut)?;
            if self.side_height(to, side) == Some(level) {
                return Ok(Tunnel { from, to });
            }
            if corners.iter().any(|h| *h <= level) {
                return Err(Refused::NoWayOut);
            }
        }
        Err(Refused::TooLong)
    }

    pub(crate) fn check_tunnel(&self, from: Pos) -> Result<(), Refused> {
        let tunnel = self.way_through(from)?;
        for p in [tunnel.from, tunnel.to] {
            let cover = self.tile(p).ok_or(Refused::OutsideMap)?.cover;
            if matches!(cover, Cover::Building(_)) || self.tunnel_at(p).is_some() {
                return Err(Refused::Occupied);
            }
        }
        if self.tunnels.iter().any(|other| self.collide(tunnel, *other)) {
            return Err(Refused::Held);
        }
        Ok(())
    }

    fn level_of(&self, t: Tunnel) -> u8 {
        self.corners(t.from).map_or(0, |c| c.into_iter().min().unwrap_or(0))
    }

    /// Whether two tunnels would meet inside the hill.
    fn collide(&self, a: Tunnel, b: Tunnel) -> bool {
        self.level_of(a) == self.level_of(b) && a.tiles().any(|p| b.tiles().any(|q| p == q))
    }

    pub(crate) fn tunnel_cost(&self, from: Pos) -> i64 {
        self.way_through(from).map_or(0, |t| t.length() as i64 * PRICE)
    }

    pub(crate) fn dig(&mut self, from: Pos) -> Result<(), Refused> {
        let tunnel = self.way_through(from)?;
        self.tunnels.push(tunnel);
        for p in [tunnel.from, tunnel.to] {
            // Digging from a road does not make it any smaller.
            let road = self.road(p).unwrap_or(Road::Street);
            self.set_cover(p, Cover::Road(road));
            self.set_zone(p, None);
        }
        Ok(())
    }

    /// Fills a tunnel in, from either entrance.
    pub(crate) fn fill_in(&mut self, tunnel: Tunnel) {
        self.tunnels.retain(|t| *t != tunnel);
        self.set_cover(tunnel.from, Cover::Empty);
        self.set_cover(tunnel.to, Cover::Empty);
    }

    /// Whether a corner of the land may sink to this height without opening a tunnel.
    pub(crate) fn covers_tunnels(&self, corner: Pos, height: u8) -> bool {
        self.tunnels.iter().all(|t| {
            let above = |p: Pos| (0..=1).contains(&(corner.x - p.x)) && (0..=1).contains(&(corner.y - p.y));
            let inside = t.tiles().any(|p| p != t.from && p != t.to && above(p));
            !inside || height > self.level_of(*t)
        })
    }

    /// Whether every tunnel goes through a hill and has its entrances. Saves may have been edited.
    pub(crate) fn tunnels_are_sound(&self) -> bool {
        self.tunnels.iter().enumerate().all(|(i, t)| {
            self.way_through(t.from) == Ok(*t)
                && self.is_road(t.from)
                && self.is_road(t.to)
                && self.tunnels[..i].iter().all(|other| !self.collide(*t, *other))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Building, Command, EAST, Ground, SOUTH, Use, WEST, footprint};

    /// A hill with a flat top, three steps high. Its slopes begin at 6 and end at 15.
    fn hill() -> City {
        let mut city = City::flat(22, 22);
        for _ in 0..3 {
            city.apply(Command::Shape(Pos::new(9, 9), (4, 4), true)).unwrap();
        }
        city
    }

    #[test]
    fn a_tunnel_joins_the_roads_on_both_sides_of_a_hill() {
        let mut city = hill();
        let (from, to) = (Pos::new(6, 10), Pos::new(15, 10));
        assert_eq!(city.way_through(from), Ok(Tunnel { from, to }));
        assert_eq!(city.way_through(to), Ok(Tunnel { from: to, to: from }));
        let before = city.funds();
        city.apply(Command::Tunnel(from)).unwrap();
        assert_eq!(before - city.funds(), 10 * PRICE);
        for p in [Pos::new(5, 10), Pos::new(16, 10), Pos::new(6, 9), Pos::new(7, 10)] {
            city.apply(Command::Road(Road::Street, p)).unwrap();
        }
        assert_eq!(city.road_mask(from), EAST | WEST, "nothing joins at its sides or above it");
        assert_eq!(city.road_mask(to), EAST | WEST);
        assert_eq!(city.road_mask(Pos::new(5, 10)), EAST);
        assert_eq!(city.road_mask(Pos::new(6, 9)) & SOUTH, 0);
        assert_eq!(city.road_mask(Pos::new(7, 10)) & WEST, 0);
        assert_eq!((city.road_beyond(from, 1), city.road_beyond(to, 3)), (to, from));
        assert_eq!(city.road_beyond(from, 3), Pos::new(5, 10));
        assert_eq!(city.surface(from), Some([0; 4]));
    }

    #[test]
    fn tunnels_need_a_hill_with_two_sides() {
        let mut city = hill();
        let dig = |city: &mut City, x, y| city.apply(Command::Tunnel(Pos::new(x, y)));
        assert_eq!(dig(&mut city, 2, 2), Err(Refused::NoSlope));
        assert_eq!(dig(&mut city, 10, 10), Err(Refused::NoSlope));
        assert_eq!(dig(&mut city, 30, 2), Err(Refused::OutsideMap));
        // The far side stays one step higher, up to the edge of the map.
        city.apply(Command::Shape(Pos::new(15, 10), (7, 1), true)).unwrap();
        assert_eq!(dig(&mut city, 6, 10), Err(Refused::NoWayOut));
        assert!(city.tunnels().is_empty());

        let mut long = City::flat(40, 12);
        long.apply(Command::Shape(Pos::new(8, 4), (24, 3), true)).unwrap();
        assert_eq!(dig(&mut long, 7, 5), Err(Refused::TooLong));
    }

    #[test]
    fn the_hill_above_can_be_used_but_not_dug_away() {
        let mut city = hill();
        city.apply(Command::Tunnel(Pos::new(6, 10))).unwrap();
        let house = Building {
            recipe: "a".into(),
            origin: Pos::new(10, 10),
            size: (1, 1),
            seed: 0,
            purpose: Use::Residential,
            level: 1,
            facing: None,
        };
        city.apply(Command::Build(house)).unwrap();
        city.apply(Command::Bulldoze(Pos::new(10, 10))).unwrap();
        // Two steps down to the roof of the tunnel, and not one more.
        let lower = Command::Shape(Pos::new(10, 10), (1, 1), false);
        city.apply(lower.clone()).unwrap();
        city.apply(lower.clone()).unwrap();
        assert_eq!(city.apply(lower.clone()), Err(Refused::Held));
        assert_eq!(city.apply(Command::Shape(Pos::new(6, 10), (1, 1), false)), Err(Refused::Held));
        assert!(city.tunnels_are_sound());

        // Another one at the same height would run into it. One above it does not.
        assert_eq!(city.check(&Command::Tunnel(Pos::new(10, 6))), Err(Refused::Held));
        let mut city = hill();
        city.apply(Command::Tunnel(Pos::new(6, 10))).unwrap();
        city.apply(Command::Tunnel(Pos::new(10, 7))).unwrap();
        assert!(city.tunnels_are_sound());
        assert_eq!(city.road_mask(Pos::new(10, 7)), SOUTH);

        city.apply(Command::Bulldoze(Pos::new(15, 10))).unwrap();
        assert!(!city.is_road(Pos::new(6, 10)) && !city.is_road(Pos::new(15, 10)));
        assert_eq!(city.tunnels().len(), 1);
    }

    #[test]
    fn tunnels_are_saved_and_wrong_ones_refused() {
        let mut city = hill();
        city.apply(Command::Tunnel(Pos::new(6, 10))).unwrap();
        let text = city.to_text();
        let loaded = City::from_text(&text).unwrap();
        assert_eq!((loaded.tunnels(), loaded.to_text()), (city.tunnels(), text.clone()));
        let line = "tunnel 6 10 15 10\n";
        assert!(text.contains(line), "{text}");
        for wrong in [
            "tunnel 6 11 15 11\n",
            "tunnel 6 10 14 10\n",
            "tunnel 6 10 15\n",
            "tunnel 6 10 15 99\n",
            &line.repeat(2),
        ] {
            assert!(City::from_text(&text.replacen(line, wrong, 1)).is_err(), "{wrong}");
        }
    }

    #[test]
    fn natural_hills_have_places_for_tunnels() {
        for seed in 0..20 {
            let city = City::generate(96, 96, seed);
            let land = footprint(Pos::new(0, 0), (96, 96))
                .filter(|p| city.tile(*p).unwrap().ground == Ground::Grass);
            let ways: Vec<i32> = land.filter_map(|p| Some(city.way_through(p).ok()?.length())).collect();
            println!("seed {seed}: {} entrances, up to {:?} long", ways.len(), ways.iter().max());
            assert!(ways.len() >= 20, "seed {seed} has only {} entrances", ways.len());
        }
    }
}
