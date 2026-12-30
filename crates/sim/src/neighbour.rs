//! Cities next to each other: which roads lead out, and what a connection is worth.
//!
//! Only one city is alive at a time. The others wait, and are seen as they were last left.

use crate::{City, Cover, NEIGHBOURS, Pos, Stats, footprint};

/// Cities along each side of the region.
pub const REGION: i32 = 3;
const LONGEST_NAME: usize = 20;
/// Residents and jobs in the smaller of two connected cities for each dollar of monthly trade.
const PEOPLE_PER_TRADE: i64 = 15;

/// What a city knows about the one beyond its edge.
#[derive(Clone, Debug, PartialEq)]
pub struct Neighbour {
    pub name: String,
    /// Whether one of its roads leads here.
    pub open: bool,
    /// Residents and jobs.
    size: i64,
    /// Homes, shops and industry it could use but does not have.
    wants: [f32; 3],
}

/// The side seen from the other city. Sides are in the order of [`NEIGHBOURS`].
pub fn opposite(side: usize) -> usize {
    (side + 2) % 4
}

/// A made-up name. The same seed always gives the same one.
pub fn town_name(seed: u32) -> String {
    const FIRST: [&str; 16] = [
        "Ash", "Birch", "Brook", "Clay", "Elm", "Fair", "Fox", "Gold", "Green", "Hart", "Lake", "Mill",
        "Oak", "Red", "Stone", "Win",
    ];
    const LAST: [&str; 10] =
        ["bridge", "bury", "dale", "field", "ford", "ham", "haven", "ton", "wick", "wood"];
    let roll = crate::noise_hash(seed as i32, 0, 41) as usize;
    format!("{}{}", FIRST[roll % FIRST.len()], LAST[roll / FIRST.len() % LAST.len()])
}

impl City {
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Names end up on screen and in saves, so they are short and printable. False if refused.
    pub fn rename(&mut self, name: &str) -> bool {
        let name = name.trim();
        let good = !name.is_empty()
            && name.chars().count() <= LONGEST_NAME
            && !name.chars().any(|c| c.is_control() || c > 'ÿ');
        if good {
            self.name = name.into();
        }
        good
    }

    /// Where in the region this city lies. Cities from before there was a region have no place yet.
    pub fn plot(&self) -> Option<(i32, i32)> {
        self.plot
    }

    /// False if there is no such place.
    pub fn settle(&mut self, plot: (i32, i32)) -> bool {
        let good = (0..REGION).contains(&plot.0) && (0..REGION).contains(&plot.1);
        if good {
            self.plot = Some(plot);
        }
        good
    }

    pub fn neighbour(&self, side: usize) -> Option<&Neighbour> {
        self.neighbours[side].as_ref()
    }

    /// Learns what lies beyond one side of the map.
    pub fn meet(&mut self, side: usize, other: Option<&City>) {
        self.neighbours[side] = other.map(|other| {
            let stats = other.stats();
            Neighbour {
                name: other.name.clone(),
                open: other.exit(opposite(side)).is_some(),
                size: stats.people_and_jobs(),
                wants: stats.gaps().map(|gap| gap.max(0.0)),
            }
        });
    }

    /// Directions in which the road at `p` runs off the map, as a mask of the direction bits.
    /// A road that only follows the edge does not count.
    pub fn ways_out(&self, p: Pos) -> u8 {
        // Most roads are not at the edge, and `road_mask` takes longer.
        let inside = p.x > 0 && p.y > 0 && p.x < self.width - 1 && p.y < self.height - 1;
        if inside || !self.is_road(p) {
            return 0;
        }
        let joined = self.road_mask(p);
        let opposite_of = |dx: i32, dy: i32| {
            NEIGHBOURS.iter().find(|(_, x, y)| (*x, *y) == (-dx, -dy)).map_or(0, |(bit, ..)| *bit)
        };
        NEIGHBOURS
            .iter()
            .filter(|(_, dx, dy)| {
                self.tile(Pos::new(p.x + dx, p.y + dy)).is_none() && joined & opposite_of(*dx, *dy) != 0
            })
            .fold(0, |mask, (bit, ..)| mask | bit)
    }

    /// Like `ways_out`, but only where the neighbour has a road as well.
    pub fn highways(&self, p: Pos) -> u8 {
        let open = |side: usize| self.neighbour(side).is_some_and(|n| n.open);
        let mask = (0..4).filter(|side| open(*side)).fold(0, |mask, side| mask | NEIGHBOURS[side].0);
        if mask == 0 { 0 } else { mask & self.ways_out(p) }
    }

    /// Where a road leaves on this side. It must come from something built, so a stray piece of
    /// road at the edge connects nothing.
    pub fn exit(&self, side: usize) -> Option<Pos> {
        let (width, height) = (self.width, self.height);
        let edge = match side {
            0 => footprint(Pos::new(0, 0), (width, 1)),
            1 => footprint(Pos::new(width - 1, 0), (1, height)),
            2 => footprint(Pos::new(0, height - 1), (width, 1)),
            _ => footprint(Pos::new(0, 0), (1, height)),
        };
        let mut seen = Vec::new();
        for start in edge.filter(|p| self.ways_out(*p) & NEIGHBOURS[side].0 != 0) {
            if seen.is_empty() {
                seen = vec![false; self.tiles.len()];
            }
            let mut open = vec![start];
            while let Some(p) = open.pop() {
                let Some(i) = self.index(p).filter(|i| !seen[*i] && self.is_road(p)) else { continue };
                seen[i] = true;
                let built = |p| matches!(self.tile(p).map(|t| t.cover), Some(Cover::Building(_)));
                if footprint(Pos::new(p.x - 2, p.y - 2), (5, 5)).any(built) {
                    return Some(start);
                }
                let joined = self.road_mask(p);
                let onward = (0..4).filter(|side| joined & NEIGHBOURS[*side].0 != 0);
                open.extend(onward.map(|side| self.road_beyond(p, side)));
            }
        }
        None
    }

    /// Adds what the connected neighbours want and pay. A neighbour only ever helps.
    pub(crate) fn trade(&self, stats: &mut Stats) -> [f32; 3] {
        let mut wants = [0.0; 3];
        let size = stats.people_and_jobs();
        for (side, neighbour) in self.neighbours.iter().enumerate() {
            let Some(n) = neighbour else { continue };
            stats.exits[side] = self.exit(side).is_some();
            stats.linked[side] = n.open && stats.exits[side];
            if stats.linked[side] {
                stats.trade += size.min(n.size) / PEOPLE_PER_TRADE;
                (0..3).for_each(|i| wants[i] += n.wants[i]);
            }
        }
        wants
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Building, Command, EAST, Road, Use};

    /// A road from the middle to one side, with buildings of one kind along it.
    fn town(side: usize, purpose: Use, buildings: i32) -> City {
        let mut city = City::flat(21, 21);
        let (_, dx, dy) = NEIGHBOURS[side];
        for i in 0..=10 {
            city.apply(Command::Road(Road::Street, Pos::new(10 + dx * i, 10 + dy * i))).unwrap();
        }
        for i in 0..buildings {
            let origin = Pos::new(10 + dx * i + dy, 10 + dy * i + dx);
            let recipe = "b".into();
            city.apply(Command::Build(Building {
                recipe,
                origin,
                size: (1, 1),
                seed: 0,
                purpose,
                level: 1,
                facing: None,
            }))
            .unwrap();
        }
        city
    }

    #[test]
    fn a_road_needs_a_town_behind_it_to_lead_anywhere() {
        for (side, (_, dx, dy)) in NEIGHBOURS.into_iter().enumerate() {
            assert_eq!(town(side, Use::Residential, 0).exit(side), None);
            let city = town(side, Use::Residential, 1);
            assert_eq!(city.exit(side), Some(Pos::new(10 + dx * 10, 10 + dy * 10)));
            assert!((0..4).filter(|other| *other != side).all(|other| city.exit(other).is_none()));
        }
        let mut along = City::flat(8, 8);
        (0..8).for_each(|y| along.apply(Command::Road(Road::Street, Pos::new(7, y))).unwrap());
        assert_eq!(along.ways_out(Pos::new(7, 4)), 0, "a road along the edge does not leave");
    }

    #[test]
    fn cities_connect_only_when_both_have_a_road() {
        let mut homes = town(1, Use::Residential, 8);
        let alone = homes.stats();
        homes.meet(1, Some(&town(1, Use::Industrial, 8)));
        assert_eq!(homes.stats().linked, [false; 4]);
        assert_eq!(homes.stats().exits, [false, true, false, false]);
        assert_eq!(homes.highways(Pos::new(20, 10)), 0);

        homes.meet(1, Some(&town(3, Use::Industrial, 8)));
        let linked = homes.stats();
        assert_eq!(linked.linked, [false, true, false, false]);
        assert_eq!(homes.highways(Pos::new(20, 10)), EAST);
        assert!(linked.trade > 0 && linked.balance() == alone.balance() + linked.trade);
        assert!(linked.demand[0] > alone.demand[0], "its jobs attract people here");

        homes.apply(Command::Bulldoze(Pos::new(15, 10))).unwrap();
        homes.meet(1, None);
        assert_eq!(homes.stats().trade, 0);
    }

    #[test]
    fn a_neighbour_never_lowers_demand() {
        for (ours, theirs) in [(8, 1), (1, 8), (8, 8)] {
            for purpose in [Use::Residential, Use::Commercial, Use::Industrial] {
                let mut city = town(1, Use::Residential, ours);
                let before = city.stats().demand;
                city.meet(1, Some(&town(3, purpose, theirs)));
                let after = city.stats().demand;
                assert!((0..3).all(|i| after[i] >= before[i]), "{before:?} {after:?}");
            }
        }
    }

    #[test]
    fn names_are_repeatable_and_checked() {
        assert_eq!(town_name(7), town_name(7));
        assert!((0..500).all(|seed| City::flat(1, 1).rename(&town_name(seed))));
        let mut city = City::flat(1, 1);
        assert!(city.rename("  Vlad's Town "));
        for bad in ["", "   ", "two\nlines", "a name that is far too long to show", "\u{1F3D9}"] {
            assert!(!city.rename(bad));
        }
        assert_eq!(city.name(), "Vlad's Town");
        assert!(!city.settle((REGION, 0)) && !city.settle((0, -1)) && city.settle((2, 2)));
    }
}
