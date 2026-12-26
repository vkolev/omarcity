//! What happens as days pass: demand, buildings going up and coming down, taxes and running costs.

use crate::{Building, City, Cover, Ground, Pos, Use, footprint};

pub const DAYS_PER_MONTH: u32 = 30;

/// People in a home, or jobs in a workplace, per tile at levels 1 to 3.
const RESIDENTS: [i64; 3] = [6, 22, 60];
const SHOP_JOBS: [i64; 3] = [5, 18, 55];
const FACTORY_JOBS: [i64; 3] = [8, 20, 40];

/// How many people a city needs before buildings of levels 1 to 3 appear.
pub const LEVEL_AT: [i64; 3] = [0, 150, 900];
/// A hundred years.
pub(crate) const LONGEST_HISTORY: usize = 1200;

/// The city at the end of one month.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Month {
    pub residents: i64,
    pub jobs: i64,
    pub funds: i64,
}

/// A building that went up or came down during a day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub at: Pos,
    pub purpose: Use,
    /// Residents or jobs gained, negative when lost.
    pub people: i64,
}

/// A building the city may choose to put up.
#[derive(Clone, Debug)]
pub struct Design {
    pub recipe: String,
    pub purpose: Use,
    pub size: (i32, i32),
    pub level: u8,
}

/// The city in numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    pub residents: i64,
    pub shop_jobs: i64,
    pub factory_jobs: i64,
    /// Homes, shops, industry. From -1, people are leaving, to 1, they are queueing up.
    pub demand: [f32; 3],
    /// Per month.
    pub income: i64,
    pub upkeep: i64,
    /// The two parts of `upkeep`.
    pub road_upkeep: i64,
    pub public_upkeep: i64,
    /// Zoned tiles with nothing on them yet, near a road: homes, shops, industry.
    pub vacant: [i64; 3],
}

impl Building {
    /// Residents or jobs.
    pub fn people(&self) -> i64 {
        let level = self.level.clamp(1, 3) as usize - 1;
        let each = match self.purpose {
            Use::Residential => RESIDENTS[level],
            Use::Commercial => SHOP_JOBS[level],
            Use::Industrial => FACTORY_JOBS[level],
            Use::Civic => 0,
        };
        each * (self.size.0 * self.size.1) as i64
    }
}

impl City {
    pub fn stats(&self) -> Stats {
        let mut s = Stats::default();
        let (mut roads, mut public) = (0.0f32, 0.0f32);
        for b in self.buildings() {
            match b.purpose {
                Use::Residential => s.residents += b.people(),
                Use::Commercial => s.shop_jobs += b.people(),
                Use::Industrial => s.factory_jobs += b.people(),
                Use::Civic => public += 8.0 * (b.size.0 * b.size.1) as f32 * b.level as f32,
            }
        }
        for tile in self.tiles.iter().filter(|t| t.cover == Cover::Road) {
            roads += if tile.ground == Ground::Water { 1.5 } else { 0.4 };
        }
        let jobs = s.shop_jobs + s.factory_jobs;
        let (people, workers) = (s.residents as f32, s.residents as f32 * 0.5);
        // Half the residents work. Shops live off residents, and industry also sells elsewhere,
        // which is what starts a city and keeps it growing.
        let gaps = [
            jobs as f32 + 30.0 - workers,
            people * 0.2 - s.shop_jobs as f32,
            people * 0.3 + 40.0 - s.factory_jobs as f32,
        ];
        let size = 40.0 + people * 0.06;
        let mood = (7.0 - self.tax as f32) * 0.09;
        s.demand = gaps.map(|gap| ((gap / size).clamp(-1.0, 1.0) + mood).clamp(-1.0, 1.0));
        s.income = (s.residents + jobs) * self.tax as i64 / 20;
        (s.road_upkeep, s.public_upkeep) = (roads.round() as i64, public.round() as i64);
        s.upkeep = s.road_upkeep + s.public_upkeep;
        for p in footprint(Pos::new(0, 0), (self.width, self.height)) {
            let Some(tile) = self.tile(p) else { continue };
            let slot = match (tile.zone, tile.cover) {
                (_, Cover::Road | Cover::Building(_)) | (None | Some(Use::Civic), _) => continue,
                (Some(Use::Residential), _) => 0,
                (Some(Use::Commercial), _) => 1,
                (Some(Use::Industrial), _) => 2,
            };
            s.vacant[slot] += self.has_road(p, (1, 1)) as i64;
        }
        s
    }

    /// Lets one day pass and tells what changed.
    pub fn tick(&mut self, designs: &[Design]) -> Vec<Change> {
        let mut changes = Vec::new();
        self.day += 1;
        let stats = self.stats();
        if self.day.is_multiple_of(DAYS_PER_MONTH) {
            self.funds += stats.income - stats.upkeep;
            if self.history.len() == LONGEST_HISTORY {
                self.history.remove(0);
            }
            let jobs = stats.shop_jobs + stats.factory_jobs;
            self.history.push(Month { residents: stats.residents, jobs, funds: self.funds });
        }
        let zoned: Vec<Pos> = footprint(Pos::new(0, 0), (self.width, self.height))
            .filter(|p| self.tile(*p).is_some_and(|t| t.zone.is_some()))
            .collect();
        if zoned.is_empty() {
            return changes;
        }
        for _ in 0..1 + zoned.len() / 90 {
            let p = zoned[self.roll(zoned.len())];
            self.develop(p, &stats, designs, &mut changes);
        }
        changes
    }

    /// Gives one zoned tile a chance to change.
    fn develop(&mut self, p: Pos, stats: &Stats, designs: &[Design], changes: &mut Vec<Change>) {
        let Some(tile) = self.tile(p) else { return };
        let Some(zone) = tile.zone else { return };
        let demand = stats.demand[match zone {
            Use::Residential => 0,
            Use::Commercial => 1,
            Use::Industrial => 2,
            Use::Civic => return,
        }];
        let luck = self.chance();
        let appeal = self.appeal(p, zone);
        let highest = match stats.residents {
            n if n >= LEVEL_AT[2] && appeal > 0.6 => 3,
            n if n >= LEVEL_AT[1] && appeal > 0.4 => 2,
            _ => 1,
        };
        if let Cover::Building(id) = tile.cover {
            let Some(b) = self.building(id) else { return };
            let (origin, size, level) = (b.origin, b.size, b.level);
            let cut_off = !self.has_road(origin, size);
            if (cut_off && luck < 0.1) || (demand < -0.2 && luck < -demand * 0.25) {
                changes.push(Change { at: origin, purpose: zone, people: -b.people() });
                self.remove(id);
            } else if !cut_off && level < highest && demand > 0.2 && luck < demand * 0.3 {
                self.build_on(p, zone, level + 1, designs, changes);
            }
        } else if luck < demand * appeal * 0.5 {
            // Towers only ever replace something. Nobody builds one on an empty field.
            let level = 1 + self.roll(highest.min(2) as usize) as u8;
            // Not every zone has a design of every level that fits here.
            let _ = (1..=level).rev().any(|level| self.build_on(p, zone, level, designs, changes));
        }
    }

    /// Puts up a building of this level that covers `p`, replacing smaller ones. False if none fits.
    fn build_on(
        &mut self,
        p: Pos,
        zone: Use,
        level: u8,
        designs: &[Design],
        changes: &mut Vec<Change>,
    ) -> bool {
        let fitting: Vec<&Design> =
            designs.iter().filter(|d| d.purpose == zone && d.level == level).collect();
        if fitting.is_empty() {
            return false;
        }
        let start = self.roll(fitting.len());
        for i in 0..fitting.len() {
            let design = fitting[(start + i) % fitting.len()];
            for shift in footprint(Pos::new(0, 0), design.size) {
                let origin = Pos::new(p.x - shift.x, p.y - shift.y);
                if !self.is_lot(origin, design.size, zone, level) {
                    continue;
                }
                let mut replaced = 0;
                for q in footprint(origin, design.size) {
                    if let Some(Cover::Building(id)) = self.tile(q).map(|t| t.cover) {
                        replaced += self.building(id).map_or(0, Building::people);
                        self.remove(id);
                    }
                }
                let seed = self.roll(1 << 16) as u32;
                let building = Building {
                    recipe: design.recipe.clone(),
                    origin,
                    size: design.size,
                    seed,
                    purpose: zone,
                    level,
                };
                changes.push(Change { at: origin, purpose: zone, people: building.people() - replaced });
                self.place(building);
                return true;
            }
        }
        false
    }

    /// Whether all of this land has the right zone, a road, and nothing as dense already.
    fn is_lot(&self, origin: Pos, size: (i32, i32), zone: Use, level: u8) -> bool {
        self.has_road(origin, size)
            && footprint(origin, size).all(|p| {
                self.tile(p).is_some_and(|t| {
                    let free = match t.cover {
                        Cover::Empty | Cover::Trees => true,
                        Cover::Road => false,
                        Cover::Building(id) => self.building(id).is_some_and(|b| b.level < level),
                    };
                    t.zone == Some(zone) && free
                })
            })
    }

    /// Whether there is a road within two tiles.
    pub fn has_road(&self, origin: Pos, size: (i32, i32)) -> bool {
        let around = Pos::new(origin.x - 2, origin.y - 2);
        footprint(around, (size.0 + 4, size.1 + 4)).any(|p| self.is_road(p))
    }

    /// How attractive a place is, from 0 to 1. Homes like green, water and public buildings and
    /// dislike industry. Shops like company. Industry does not mind.
    pub fn appeal(&self, p: Pos, zone: Use) -> f32 {
        let mut score: f32 = match zone {
            Use::Residential => 0.55,
            Use::Commercial => 0.4,
            _ => 0.8,
        };
        for q in footprint(Pos::new(p.x - 4, p.y - 4), (9, 9)) {
            let Some(tile) = self.tile(q) else { continue };
            let neighbour = match tile.cover {
                Cover::Building(id) => self.building(id).map(|b| b.purpose),
                _ => None,
            };
            score += match (zone, neighbour) {
                (Use::Residential, Some(Use::Industrial)) => -0.05,
                (Use::Residential | Use::Commercial, Some(Use::Civic)) => 0.05,
                (Use::Commercial, Some(Use::Residential | Use::Commercial)) => 0.015,
                (Use::Residential, None) if tile.cover == Cover::Trees => 0.02,
                (Use::Residential, None) if tile.ground == Ground::Water => 0.015,
                _ => 0.0,
            };
        }
        score.clamp(0.05, 1.0)
    }

    fn roll(&mut self, sides: usize) -> usize {
        self.dice = self.dice.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.dice;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) % sides as u64) as usize
    }

    fn chance(&mut self) -> f32 {
        self.roll(1 << 20) as f32 / (1 << 20) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;

    fn designs() -> Vec<Design> {
        let mut all = Vec::new();
        for purpose in [Use::Residential, Use::Commercial, Use::Industrial] {
            for (level, size) in [(1, (1, 1)), (1, (2, 1)), (2, (1, 1)), (3, (2, 2))] {
                all.push(Design { recipe: format!("{purpose:?}{level}"), purpose, size, level });
            }
        }
        all
    }

    /// Streets every five tiles, homes on the left, then shops, then industry.
    fn town(blocks: i32) -> City {
        let side = blocks * 5 + 1;
        let mut city = City::flat(side, side);
        for p in footprint(Pos::new(0, 0), (side, side)) {
            let zone = match p.x * 10 / side {
                0..=5 => Use::Residential,
                6..=7 => Use::Commercial,
                _ => Use::Industrial,
            };
            let street = p.x % 5 == 0 || p.y % 5 == 0;
            city.apply(if street { Command::Road(p) } else { Command::Zone(p, zone) }).unwrap();
        }
        city
    }

    fn pass(city: &mut City, days: u32) {
        let designs = designs();
        (0..days).for_each(|_| drop(city.tick(&designs)));
    }

    #[test]
    fn a_sensible_town_grows_and_earns() {
        let mut city = town(4);
        pass(&mut city, 360);
        let (after, funds) = (city.stats(), city.funds());
        assert!((150..2500).contains(&after.residents), "{after:?}");
        assert!(after.shop_jobs > 0 && after.factory_jobs > 0, "{after:?}");
        assert!(after.income > after.upkeep, "{after:?}");
        pass(&mut city, 1800);
        assert!(city.stats().residents > after.residents * 2, "{:?}", city.stats());
        assert!(city.funds() > funds);
        assert!(city.buildings().any(|b| b.level > 1), "nothing dense was built");
    }

    #[test]
    fn nothing_grows_without_roads_or_zones() {
        let mut city = City::flat(20, 20);
        pass(&mut city, 100);
        for p in footprint(Pos::new(5, 5), (6, 6)) {
            city.apply(Command::Zone(p, Use::Residential)).unwrap();
        }
        pass(&mut city, 300);
        assert_eq!(city.building_count(), 0);
    }

    #[test]
    fn very_high_taxes_drive_people_away() {
        let mut city = town(4);
        pass(&mut city, 720);
        let before = city.stats().residents;
        city.set_tax(20);
        pass(&mut city, 720);
        assert!(city.stats().residents < before / 2, "{before} then {:?}", city.stats());
    }

    #[test]
    fn buildings_leave_when_their_road_is_gone() {
        let mut city = town(2);
        pass(&mut city, 360);
        assert!(city.building_count() > 5);
        for p in footprint(Pos::new(0, 0), (11, 11)) {
            if city.is_road(p) {
                city.apply(Command::Bulldoze(p)).unwrap();
            }
        }
        pass(&mut city, 2000);
        assert_eq!(city.building_count(), 0);
    }

    /// Tiles and the list of buildings must always agree, however much is torn down and rebuilt.
    #[test]
    fn tiles_and_buildings_stay_in_step() {
        let mut city = town(4);
        for _ in 0..40 {
            pass(&mut city, 50);
            for p in footprint(Pos::new(0, 0), (city.width(), city.height())) {
                if let Cover::Building(id) = city.tile(p).unwrap().cover {
                    let b = city.building(id).expect("tile points at a missing building");
                    assert!(footprint(b.origin, b.size).any(|q| q == p));
                }
            }
            let covered: i32 = city.buildings().map(|b| b.size.0 * b.size.1).sum();
            let tiles = city.tiles.iter().filter(|t| matches!(t.cover, Cover::Building(_))).count();
            assert_eq!(covered as usize, tiles);
        }
    }

    #[test]
    #[ignore = "prints a table for tuning the balance"]
    fn balance() {
        let mut city = town(8);
        println!("start {}", city.funds());
        for year in 1..=12 {
            pass(&mut city, 360);
            println!("year {year}: {:?} funds {}", city.stats(), city.funds());
        }
    }

    /// A small, loose town like the first one Vlad played, which stalled under the old rules.
    #[test]
    fn a_loose_little_town_does_not_stall() {
        let mut city = City::flat(60, 60);
        for x in 5..50 {
            city.apply(Command::Road(Pos::new(x, 10))).unwrap();
            city.apply(Command::Road(Pos::new(x, 20))).unwrap();
        }
        for y in 11..20 {
            city.apply(Command::Road(Pos::new(5, y))).unwrap();
        }
        let mut zone = |x: i32, size, zone| {
            for p in footprint(Pos::new(x, 11), size) {
                city.apply(Command::Zone(p, zone)).unwrap();
            }
        };
        zone(8, (22, 2), Use::Residential);
        zone(31, (6, 2), Use::Commercial);
        zone(40, (9, 2), Use::Industrial);
        pass(&mut city, 360);
        assert!(city.stats().income > city.stats().upkeep, "{:?}", city.stats());
        pass(&mut city, 720);
        assert!(city.stats().residents > 300, "{:?}", city.stats());
        assert!(city.buildings().any(|b| b.level == 2), "nothing dense in three years");
        assert_eq!(city.history().len(), 36);
    }

    #[test]
    fn reported_changes_add_up() {
        let mut city = town(4);
        let designs = designs();
        let changes: Vec<Change> = (0..900).flat_map(|_| city.tick(&designs)).collect();
        let homes = changes.iter().filter(|c| c.purpose == Use::Residential);
        assert_eq!(homes.map(|c| c.people).sum::<i64>(), city.stats().residents);
    }
}
