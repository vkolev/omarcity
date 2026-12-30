//! Streets, avenues and highways: what they cost and how much traffic they carry.

use crate::{City, Cover, Ground, Pos};

/// From the smallest to the largest. A road can be widened where it lies, but never narrowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Road {
    Street,
    /// Trees in the middle, and room for more than twice the traffic.
    Avenue,
    /// Fast, and carries the most. Nobody likes to live beside one.
    Highway,
}

impl Road {
    pub const ALL: [Road; 3] = [Road::Street, Road::Avenue, Road::Highway];

    /// Trips a day that it carries without trouble.
    pub fn capacity(self) -> f32 {
        [320.0, 800.0, 2000.0][self as usize]
    }

    /// For one tile of level land.
    pub fn price(self) -> i64 {
        [10, 40, 120][self as usize]
    }

    /// Each month for one tile on land. Bridges cost several times as much.
    pub fn upkeep(self) -> f32 {
        [0.4, 1.2, 3.0][self as usize]
    }

    /// How long it takes to pass one tile when the road is empty. Drivers choose the quickest way.
    pub(crate) fn slowness(self) -> f32 {
        [100.0, 85.0, 50.0][self as usize]
    }

    /// What homes nearby think of it, for each tile.
    pub(crate) fn pleasantness(self) -> f32 {
        [0.0, 0.005, -0.02][self as usize]
    }
}

impl City {
    /// What kind of road lies here, if any.
    pub fn road(&self, p: Pos) -> Option<Road> {
        match self.tile(p)?.cover {
            Cover::Road(road) => Some(road),
            _ => None,
        }
    }

    pub fn is_road(&self, p: Pos) -> bool {
        self.road(p).is_some()
    }

    pub(crate) fn road_cost(&self, road: Road, p: Pos) -> i64 {
        let over_water = self.tile(p).is_some_and(|t| t.ground == Ground::Water);
        let whole = road.price()
            * match over_water {
                true => 5,
                false if !self.is_level(p) => 2,
                false => 1,
            };
        // Much of a broken road can be used again.
        if self.ruin(p).is_some_and(|r| r.road.is_some()) { whole / 2 } else { whole }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Refused, Use};

    #[test]
    fn roads_can_be_widened_but_never_narrowed() {
        let mut city = City::flat(5, 5);
        let (p, funds) = (Pos::new(2, 2), city.funds());
        city.apply(Command::Road(Road::Street, p)).unwrap();
        city.apply(Command::Road(Road::Highway, p)).unwrap();
        assert_eq!((city.road(p), city.funds()), (Some(Road::Highway), funds - 130));
        for road in Road::ALL {
            assert_eq!(city.apply(Command::Road(road, p)), Err(Refused::Occupied), "{road:?}");
        }
        assert_eq!(city.funds(), funds - 130);
        city.apply(Command::Bulldoze(p)).unwrap();
        assert_eq!(city.road(p), None);
        // Zoned land makes room for any road.
        city.apply(Command::Zone(p, Use::Residential)).unwrap();
        city.apply(Command::Road(Road::Avenue, p)).unwrap();
        assert_eq!(city.tile(p).unwrap().zone, None);
    }

    #[test]
    fn every_kind_of_road_is_saved() {
        let mut city = City::flat(4, 4);
        for (x, road) in Road::ALL.into_iter().enumerate() {
            let p = Pos::new(x as i32, 1);
            city.tiles[4].ground = Ground::Water;
            city.apply(Command::Road(road, p)).unwrap();
        }
        let loaded = City::from_text(&city.to_text()).unwrap();
        assert_eq!(loaded.tiles, city.tiles);
    }

    #[test]
    fn a_wider_road_ends_a_jam_and_drivers_prefer_it() {
        let mut city = City::flat(24, 9);
        city.set_funds(1_000_000);
        let build = |city: &mut City, x, y, purpose, level| {
            let (recipe, origin) = ("a".into(), Pos::new(x, y));
            let building =
                crate::Building { recipe, origin, size: (1, 1), seed: 0, purpose, level, facing: None };
            city.apply(Command::Build(building)).unwrap();
        };
        (1..23).for_each(|x| city.apply(Command::Road(Road::Street, Pos::new(x, 4))).unwrap());
        for (x, y) in (1..7).flat_map(|x| [(x, 2), (x, 3), (x, 5)]) {
            build(&mut city, x, y, Use::Residential, 3);
        }
        build(&mut city, 22, 3, Use::Industrial, 1);
        city.refresh();
        let middle = Pos::new(14, 4);
        assert!(city.traffic(middle) > 1.5 && city.stats().jammed > 0.5);
        let upkeep = city.stats().road_upkeep;
        (1..23).for_each(|x| city.apply(Command::Road(Road::Avenue, Pos::new(x, 4))).unwrap());
        city.refresh();
        assert!(city.traffic(middle) < 1.0 && city.stats().jammed == 0.0, "{}", city.traffic(middle));
        assert!(city.stats().road_upkeep > 2 * upkeep);
        // A highway round the houses is longer, but quicker.
        for (x, y) in (9..20).map(|x| (x, 7)).chain([(9, 5), (9, 6), (19, 5), (19, 6)]) {
            city.apply(Command::Road(Road::Highway, Pos::new(x, y))).unwrap();
        }
        city.refresh();
        assert!(city.traffic(Pos::new(14, 7)) > 0.0);
    }
}
