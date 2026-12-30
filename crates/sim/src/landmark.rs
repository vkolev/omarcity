//! Landmarks: one of each in a city, earned by how it is run, and then still to be paid for.

use crate::{Building, City, Cover, Ground, Pos, Refused, Stats, Use, footprint};

/// How far a landmark raises the value of the land, in tiles from its middle, and by how much there.
pub const FAME_REACH: f32 = 14.0;
const FAME: f32 = 0.15;
/// How high an observatory has to stand, in steps.
pub const OBSERVATORY_HEIGHT: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Landmark {
    Lighthouse,
    Observatory,
    PalmHouse,
    Opera,
    TradeHall,
    TvTower,
    Memorial,
}

/// What a city still has to do for a landmark.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wish {
    People(i64),
    /// The share of residents that schools have to reach.
    Schools(f32),
    /// Homes may have at most this much pollution.
    CleanAir(f32),
    Visitors(i64),
    /// Connected cities next door.
    Neighbours(usize),
    /// As many people as before the last disaster.
    Recovery,
}

impl Wish {
    fn is_granted(self, s: &Stats) -> bool {
        match self {
            Wish::People(n) => s.residents >= n,
            Wish::Schools(share) => s.coverage[crate::Service::School as usize] >= share,
            Wish::CleanAir(most) => s.pollution <= most,
            Wish::Visitors(n) => s.visitors >= n,
            Wish::Neighbours(n) => s.linked.iter().filter(|l| **l).count() >= n,
            Wish::Recovery => s.recovered,
        }
    }
}

impl Landmark {
    /// Roughly in the order a city earns them.
    pub const ALL: [Landmark; 7] = [
        Landmark::Lighthouse,
        Landmark::Observatory,
        Landmark::PalmHouse,
        Landmark::Opera,
        Landmark::TradeHall,
        Landmark::TvTower,
        Landmark::Memorial,
    ];

    fn wishes(self) -> &'static [Wish] {
        match self {
            Landmark::Lighthouse => &[Wish::People(800)],
            Landmark::Observatory => &[Wish::People(1_500), Wish::Schools(0.8)],
            Landmark::PalmHouse => &[Wish::People(2_000), Wish::CleanAir(0.1)],
            Landmark::Opera => &[Wish::People(2_500), Wish::Visitors(250)],
            Landmark::TradeHall => &[Wish::Neighbours(2)],
            Landmark::TvTower => &[Wish::People(5_000)],
            Landmark::Memorial => &[Wish::Recovery],
        }
    }

    /// The first thing missing before a city with these numbers may build it.
    pub fn wish(self, s: &Stats) -> Option<Wish> {
        self.wishes().iter().copied().find(|w| !w.is_granted(s))
    }

    pub fn price(self) -> i64 {
        [12_000, 18_000, 22_000, 28_000, 25_000, 40_000, 8_000][self as usize]
    }

    /// Per month.
    pub fn upkeep(self) -> i64 {
        [50, 80, 100, 140, 120, 160, 20][self as usize]
    }

    /// People who come to see it.
    pub(crate) fn seats(self) -> i64 {
        [20, 30, 40, 60, 60, 60, 20][self as usize]
    }
}

impl City {
    /// Whether this landmark stands already.
    pub fn has_landmark(&self, landmark: Landmark) -> bool {
        self.buildings().any(|b| b.purpose == Use::Landmark(landmark))
    }

    /// Lets every landmark be built without earning it. For sandboxes and test towns, never saved.
    pub fn grant_landmarks(&mut self) {
        self.granted = true;
    }

    /// Whether the city may build this landmark on a lot that is otherwise fine.
    pub(crate) fn check_landmark(
        &self,
        landmark: Landmark,
        origin: Pos,
        size: (i32, i32),
    ) -> Result<(), Refused> {
        if self.has_landmark(landmark) {
            return Err(Refused::OnlyOne);
        }
        if !self.granted && landmark.wish(&self.stats()).is_some() {
            return Err(Refused::NotEarned);
        }
        let around = Pos::new(origin.x - 1, origin.y - 1);
        let is_water = |p: Pos| {
            self.tile(p).is_some_and(|t| t.ground == Ground::Water && !matches!(t.cover, Cover::Road(_)))
        };
        match landmark {
            Landmark::Lighthouse if !footprint(around, (size.0 + 2, size.1 + 2)).any(is_water) => {
                Err(Refused::NotByWater)
            }
            Landmark::Observatory
                if self.lot_level(origin, size).is_none_or(|level| level < OBSERVATORY_HEIGHT) =>
            {
                Err(Refused::TooLow)
            }
            _ => Ok(()),
        }
    }

    /// How much landmarks add to the appeal of each tile. Several do not add up, or a cluster of them
    /// would be worth more than a city.
    pub(crate) fn fame(&self) -> Vec<f32> {
        let mut fame = vec![0.0f32; self.tiles.len()];
        for b in self.buildings().filter(|b| matches!(b.purpose, Use::Landmark(_))) {
            let reach = FAME_REACH.ceil() as i32;
            let corner = Pos::new(b.origin.x - reach, b.origin.y - reach);
            for p in footprint(corner, (b.size.0 + 2 * reach, b.size.1 + 2 * reach)) {
                if let Some(i) = self.index(p) {
                    fame[i] = fame[i].max(FAME * (1.0 - b.distance(p) / FAME_REACH).max(0.0));
                }
            }
        }
        fame
    }
}

impl Building {
    /// From its middle to the middle of a tile.
    fn distance(&self, p: Pos) -> f32 {
        let dx = (2 * p.x + 1 - 2 * self.origin.x - self.size.0) as f32;
        let dy = (2 * p.y + 1 - 2 * self.origin.y - self.size.1) as f32;
        (dx * dx + dy * dy).sqrt() / 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;

    fn landmark(landmark: Landmark, x: i32, y: i32) -> Command {
        let (recipe, origin, purpose) = ("l".into(), Pos::new(x, y), Use::Landmark(landmark));
        Command::Build(Building { recipe, origin, size: (2, 2), seed: 0, purpose, level: 3, facing: None })
    }

    fn rich() -> City {
        let mut city = City::flat(40, 40);
        city.set_funds(1_000_000);
        city
    }

    #[test]
    fn landmarks_are_earned_and_there_is_only_one_of_each() {
        let mut city = rich();
        assert_eq!(city.apply(landmark(Landmark::TvTower, 10, 10)), Err(Refused::NotEarned));
        assert_eq!(city.funds(), 1_000_000);
        for p in footprint(Pos::new(20, 20), (10, 10)) {
            let (recipe, purpose) = ("h".into(), Use::Residential);
            let home = Building { recipe, origin: p, size: (1, 1), seed: 0, purpose, level: 3, facing: None };
            city.apply(Command::Build(home)).unwrap();
        }
        assert_eq!(city.stats().residents, 6_000);
        let before = city.funds();
        city.apply(landmark(Landmark::TvTower, 10, 10)).unwrap();
        assert_eq!(city.funds(), before - Landmark::TvTower.price());
        assert_eq!(city.apply(landmark(Landmark::TvTower, 14, 14)), Err(Refused::OnlyOne));
        // Losing the people again does not take it away.
        let loaded = City::from_text(&city.to_text()).unwrap();
        assert!(loaded.has_landmark(Landmark::TvTower) && !loaded.has_landmark(Landmark::Opera));
        // Torn down, it can be built somewhere else.
        city.apply(Command::Bulldoze(Pos::new(10, 10))).unwrap();
        city.apply(landmark(Landmark::TvTower, 14, 14)).unwrap();
    }

    #[test]
    fn wishes_come_one_after_the_other() {
        let mut s = Stats::default();
        assert_eq!(Landmark::Observatory.wish(&s), Some(Wish::People(1_500)));
        s.residents = 1_500;
        assert_eq!(Landmark::Observatory.wish(&s), Some(Wish::Schools(0.8)));
        s.coverage = [1.0; 4];
        assert_eq!(Landmark::Observatory.wish(&s), None);
        s.linked = [true, false, false, true];
        assert_eq!(Landmark::TradeHall.wish(&s), None);
    }

    #[test]
    fn some_landmarks_need_the_right_place() {
        let mut city = rich();
        city.grant_landmarks();
        assert_eq!(city.apply(landmark(Landmark::Lighthouse, 10, 10)), Err(Refused::NotByWater));
        let i = city.index(Pos::new(12, 10)).unwrap();
        city.tiles[i].ground = Ground::Water;
        city.apply(landmark(Landmark::Lighthouse, 10, 10)).unwrap();
        assert_eq!(city.apply(landmark(Landmark::Observatory, 25, 25)), Err(Refused::TooLow));
        for _ in 0..OBSERVATORY_HEIGHT {
            city.apply(Command::Shape(Pos::new(25, 25), (2, 2), true)).unwrap();
        }
        city.apply(landmark(Landmark::Observatory, 25, 25)).unwrap();
    }

    #[test]
    fn a_landmark_makes_the_land_around_it_dear() {
        let mut city = rich();
        city.grant_landmarks();
        city.refresh();
        let value = |city: &City, x| city.land_value(Pos::new(x, 10));
        let (near, far) = (value(&city, 18), value(&city, 35));
        city.apply(landmark(Landmark::Opera, 10, 10)).unwrap();
        city.refresh();
        assert!(value(&city, 18) > near + 0.03, "{} was {near}", value(&city, 18));
        assert_eq!(value(&city, 35), far);
    }
}
