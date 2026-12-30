//! Cities next to each other: which roads lead out, and what a connection is worth.
//!
//! Only one city is alive at a time. The others wait, and are seen as they were last left.
//!
//! Two neighbours connect through a sign on their shared edge: a road has to leave the map exactly there,
//! in both cities. The first city to meet the other chooses the place, and the other one takes it over.

use crate::{City, Cover, Ground, NEIGHBOURS, Pos, Road, Stats, footprint, noise_hash};

/// Cities along each side of the region.
pub const REGION: i32 = 3;
/// Regions a player may have, far more than anyone needs, so that saves stay sane.
pub const MOST_REGIONS: u32 = 999;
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

    /// Which of the player's regions it lies in. Cities from before there were several lie in the first.
    pub fn region(&self) -> u32 {
        self.region
    }

    /// False if there is no such region.
    pub fn join(&mut self, region: u32) -> bool {
        let good = (1..=MOST_REGIONS).contains(&region);
        if good {
            self.region = region;
        }
        good
    }

    pub fn neighbour(&self, side: usize) -> Option<&Neighbour> {
        self.neighbours[side].as_ref()
    }

    /// Learns what lies beyond one side of the map, and agrees with it on a place for the sign.
    pub fn meet(&mut self, side: usize, other: Option<&City>) {
        let Some(other) = other else {
            self.neighbours[side] = None;
            return;
        };
        let fits = |city: &City, side: usize, along: &i32| city.edge_tile(side, *along).is_some();
        let theirs = other.signs[opposite(side)].filter(|a| fits(self, side, a));
        let ours = self.signs[side].filter(|a| fits(other, opposite(side), a));
        let along = theirs.or(ours).or_else(|| self.choose_sign(side, other));
        self.signs[side] = along;
        if let Some(along) = along {
            self.lay_sign_road(side, along);
        }
        let stats = other.stats();
        self.neighbours[side] = Some(Neighbour {
            name: other.name.clone(),
            open: along.is_some_and(|a| {
                other.leads_out(opposite(side), other.edge_tile(opposite(side), a)).is_some()
            }),
            size: stats.people_and_jobs(),
            wants: stats.gaps().map(|gap| gap.max(0.0)),
        });
    }

    /// The tile at the edge on this side, counted along it. None outside the map.
    pub fn edge_tile(&self, side: usize, along: i32) -> Option<Pos> {
        let (width, height) = (self.width, self.height);
        let p = match side {
            0 => Pos::new(along, 0),
            1 => Pos::new(width - 1, along),
            2 => Pos::new(along, height - 1),
            _ => Pos::new(0, along),
        };
        self.tile(p).map(|_| p)
    }

    /// Where the sign towards the neighbour on this side stands. Only where there is one.
    pub fn sign(&self, side: usize) -> Option<Pos> {
        self.neighbours[side].as_ref()?;
        self.edge_tile(side, self.signs[side]?)
    }

    /// The side whose sign stands here.
    pub fn sign_at(&self, p: Pos) -> Option<usize> {
        (0..4).find(|side| self.sign(*side) == Some(p))
    }

    /// The direction bit towards the neighbour, where its sign stands. A road there always leads off the map.
    pub fn off_map(&self, p: Pos) -> u8 {
        self.sign_at(p).map_or(0, |side| NEIGHBOURS[side].0)
    }

    /// Only for loading saves. False if there is no such place.
    pub(crate) fn put_sign(&mut self, side: usize, along: i32) -> bool {
        let good = side < 4 && self.edge_tile(side, along).is_some();
        if good {
            self.signs[side] = Some(along);
        }
        good
    }

    /// Along the edge, for saves.
    pub(crate) fn signs(&self) -> [Option<i32>; 4] {
        self.signs
    }

    /// Where a road of either city already leaves this edge, so that old connections keep working.
    /// Otherwise free land on both sides, near the middle, always the same for these two places.
    fn choose_sign(&self, side: usize, other: &City) -> Option<i32> {
        let along_of = |p: Pos| if side % 2 == 0 { p.x } else { p.y };
        let fits = |along: &i32| other.edge_tile(opposite(side), *along).is_some();
        let ours = self.leads_out(side, self.edge(side)).map(along_of);
        let theirs = other.leads_out(opposite(side), other.edge(opposite(side))).map(along_of);
        let any_road = self.edge(side).find(|p| self.ways_out(*p) & NEIGHBOURS[side].0 != 0).map(along_of);
        if let Some(along) = [ours, theirs, any_road].into_iter().flatten().find(fits) {
            return Some(along);
        }
        let length = self.length(side).min(other.length(opposite(side)));
        if length < 3 {
            return None;
        }
        let free = |city: &City, p: Option<Pos>| {
            p.and_then(|p| city.tile(p)).is_some_and(|t| {
                t.ground == Ground::Grass && matches!(t.cover, Cover::Empty | Cover::Trees | Cover::Road(_))
            })
        };
        let suits = |along: i32| {
            free(self, self.edge_tile(side, along)) && free(other, other.edge_tile(opposite(side), along))
        };
        // The same edge seen from either city gives the same roll.
        let plots = [self.plot, other.plot].map(|p| p.unwrap_or((0, 0)));
        let (low, high) = (plots[0].min(plots[1]), plots[0].max(plots[1]));
        let roll = noise_hash(low.0 * 7 + high.0, low.1 * 7 + high.1, self.region);
        let start = length / 4 + (roll % (length as u32 / 2).max(1)) as i32;
        // Outwards from there, staying off the corners, which belong to two edges.
        let tries = (0..length).flat_map(|d| [start - d, start + d]).filter(|a| (1..length - 1).contains(a));
        let found = tries.clone().find(|a| suits(*a));
        found.or_else(|| tries.into_iter().next())
    }

    /// Every tile of the edge on this side.
    fn edge(&self, side: usize) -> impl Iterator<Item = Pos> + '_ {
        (0..self.length(side)).filter_map(move |along| self.edge_tile(side, along))
    }

    /// Tiles along the edge on this side.
    fn length(&self, side: usize) -> i32 {
        if side % 2 == 0 { self.width } else { self.height }
    }

    /// A short piece of highway under the sign, on free land, so that the place is plain to see.
    fn lay_sign_road(&mut self, side: usize, along: i32) {
        let Some(p) = self.edge_tile(side, along) else { return };
        let free = self
            .tile(p)
            .is_some_and(|t| t.ground == Ground::Grass && matches!(t.cover, Cover::Empty | Cover::Trees));
        if free && self.ruin(p).is_none() {
            self.set_cover(p, Cover::Road(Road::Highway));
            self.set_zone(p, None);
        }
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

    /// Like `ways_out`, but only at a sign, and where the neighbour has a road there as well.
    pub fn highways(&self, p: Pos) -> u8 {
        let open = |side: usize| self.neighbour(side).is_some_and(|n| n.open);
        match self.sign_at(p) {
            Some(side) if open(side) => NEIGHBOURS[side].0 & self.ways_out(p),
            _ => 0,
        }
    }

    /// Where a road leaves on this side: at the sign, and nowhere else.
    pub fn exit(&self, side: usize) -> Option<Pos> {
        self.leads_out(side, self.signs[side].and_then(|along| self.edge_tile(side, along)))
    }

    /// The first of these tiles where a road leaves the map on this side. It must come from something
    /// built, so a stray piece of road at the edge connects nothing.
    fn leads_out(&self, side: usize, tiles: impl IntoIterator<Item = Pos>) -> Option<Pos> {
        let mut seen = Vec::new();
        for start in tiles.into_iter().filter(|p| self.ways_out(*p) & NEIGHBOURS[side].0 != 0) {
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
    use crate::{Building, Command, EAST, Refused, Road, Use};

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

    /// A town, after meeting an empty map on every side.
    fn met(side: usize, purpose: Use, buildings: i32) -> City {
        let mut city = town(side, purpose, buildings);
        (0..4).for_each(|side| city.meet(side, Some(&City::flat(21, 21))));
        city
    }

    #[test]
    fn a_road_needs_a_town_behind_it_to_lead_anywhere() {
        for (side, (_, dx, dy)) in NEIGHBOURS.into_iter().enumerate() {
            assert_eq!(met(side, Use::Residential, 0).exit(side), None);
            assert_eq!(town(side, Use::Residential, 1).exit(side), None, "no neighbour, no sign");
            let city = met(side, Use::Residential, 1);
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
    fn a_sign_stands_on_free_land_and_both_cities_agree_on_it() {
        let mut first = City::flat(21, 21);
        let mut second = City::flat(21, 21);
        first.settle((1, 1));
        second.settle((2, 1));
        first.meet(1, Some(&second));
        let sign = first.sign(1).unwrap();
        assert!(sign.x == 20 && (5..16).contains(&sign.y), "near the middle of the edge: {sign:?}");
        assert_eq!(first.road(sign), Some(Road::Highway), "a piece of highway shows the place");
        assert_eq!(first.off_map(sign), EAST);
        assert_eq!(first.check(&Command::Bulldoze(sign)), Err(Refused::Border));

        // The other city takes the place over, wherever its own roll would have put it.
        second.meet(3, Some(&first));
        assert_eq!(second.sign(3), Some(Pos::new(0, sign.y)));
        let again = City::from_text(&first.to_text()).unwrap();
        assert_eq!(again.signs(), first.signs());
    }

    #[test]
    fn only_a_road_to_the_sign_connects() {
        let mut theirs = town(3, Use::Industrial, 8);
        theirs.meet(1, None);
        let mut ours = City::flat(21, 21);
        ours.meet(1, Some(&theirs));
        assert_eq!(ours.sign(1), Some(Pos::new(20, 10)), "where their road already leaves");
        assert!(ours.neighbour(1).unwrap().open);

        // A road to the same edge, two tiles away from the sign.
        let mut ours = City::flat(21, 21);
        let mut theirs = town(3, Use::Industrial, 8);
        theirs.signs[3] = Some(12);
        ours.meet(1, Some(&theirs));
        assert!(!ours.neighbour(1).unwrap().open, "their road misses the sign");
        for x in 10..=20 {
            ours.apply(Command::Road(Road::Street, Pos::new(x, 10))).ok();
        }
        ours.apply(Command::Zone(Pos::new(12, 11), Use::Residential)).unwrap();
        let house = Building {
            recipe: "b".into(),
            origin: Pos::new(12, 11),
            size: (1, 1),
            seed: 0,
            purpose: Use::Residential,
            level: 1,
            facing: None,
        };
        ours.apply(Command::Build(house)).unwrap();
        assert_eq!(ours.exit(1), None, "ours misses it too");
        for y in 10..=12 {
            ours.apply(Command::Road(Road::Street, Pos::new(19, y))).ok();
        }
        assert_eq!(ours.exit(1), Some(Pos::new(20, 12)));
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
        assert!(city.rename("  Mayor's Town "));
        for bad in ["", "   ", "two\nlines", "a name that is far too long to show", "\u{1F3D9}"] {
            assert!(!city.rename(bad));
        }
        assert_eq!(city.name(), "Mayor's Town");
        assert!(!city.settle((REGION, 0)) && !city.settle((0, -1)) && city.settle((2, 2)));
        assert!(!city.join(0) && !city.join(MOST_REGIONS + 1) && city.join(2) && city.region() == 2);
    }
}
