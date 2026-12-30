//! What happens as days pass: demand, buildings going up and coming down, taxes and running costs.

use crate::{Building, City, Cover, Facing, Ground, Pos, Service, Tunnel, Use, footprint, tunnel};

pub const DAYS_PER_MONTH: u32 = 30;

/// People in a home, or jobs in a workplace, per tile at levels 1 to 3.
const RESIDENTS: [i64; 3] = [6, 22, 60];
const SHOP_JOBS: [i64; 3] = [5, 18, 55];
const FACTORY_JOBS: [i64; 3] = [8, 20, 40];

/// How many people a city needs before buildings of levels 1 to 3 appear.
pub const LEVEL_AT: [i64; 3] = [0, 150, 900];
/// How attractive a place has to be for them.
pub const APPEAL_FOR: [f32; 3] = [0.0, 0.4, 0.6];
/// Taxes nobody minds, in percent, before there is any government.
const FAIR_TAX: u8 = 7;
/// Each government building makes people accept one percent more, but only one for this many people.
pub const PEOPLE_PER_OFFICE: i64 = 1000;
const MOST_OFFICES: i64 = 3;
/// Visitors a place of culture has room for, per tile and level.
const SEATS: i64 = 10;
/// Taxes follow the value of the land: this much on worthless land, and this much more on the best.
const TAX_BY_VALUE: (f32, f32) = (0.6, 0.8);
/// Lost each month for every job in a shop where crime is at its worst.
const THEFT: f32 = 0.25;
/// How much demand falls for homes, shops and industry when every trip goes through a jam.
const JAMS_DETER: [f32; 3] = [0.1, 0.1, 0.15];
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
    /// Where its front looks as drawn.
    pub front: Facing,
}

impl Design {
    /// Its lot, lying as drawn or across.
    pub fn lot(&self, across: bool) -> (i32, i32) {
        if across { (self.size.1, self.size.0) } else { self.size }
    }

    /// The sides it may look at when its lot lies as drawn or across. A square one turns any way,
    /// and never lies across.
    pub fn sides(&self, across: bool) -> Option<Vec<Facing>> {
        let square = self.size.0 == self.size.1;
        match (square, across) {
            (true, true) => None,
            (true, false) => Some(Facing::ALL.to_vec()),
            (false, _) => {
                Some(Facing::ALL.into_iter().filter(|f| f.is_across(self.front) == across).collect())
            }
        }
    }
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
    /// The share of residents each service reaches, in the order of `Service::ALL`.
    pub coverage: [f32; 4],
    /// People who come for culture. Never more than an eighth of the residents.
    pub visitors: i64,
    /// Government buildings standing, whether or not the city is large enough to use them all.
    pub offices: i64,
    /// Taxes above this many percent drive people away.
    pub fair_tax: u8,
    /// Whether the city is as large again as before its last disaster.
    pub recovered: bool,
    /// Earned each month from connected neighbours.
    pub trade: i64,
    /// Lost to crime each month.
    pub stolen: i64,
    /// Paid to the bank each month, interest and all.
    pub loan: i64,
    /// The share of trips that go through a jam.
    pub jammed: f32,
    /// What the average resident lives with, from 0 to 1.
    pub pollution: f32,
    pub crime: f32,
    pub land_value: f32,
    /// Sides with a neighbour that our roads reach, and those where its roads reach us too.
    pub exits: [bool; 4],
    pub linked: [bool; 4],
}

impl Stats {
    /// What is left each month.
    pub fn balance(&self) -> i64 {
        self.income + self.trade - self.upkeep - self.stolen - self.loan
    }

    pub(crate) fn people_and_jobs(&self) -> i64 {
        self.residents + self.shop_jobs + self.factory_jobs
    }

    /// Homes, shops and industry missing, in people. Negative when there are too many.
    /// Half the residents work. Shops live off residents and visitors, and industry also sells elsewhere,
    /// which is what starts a city and keeps it growing.
    pub(crate) fn gaps(&self) -> [f32; 3] {
        let (people, jobs) = (self.residents as f32, (self.shop_jobs + self.factory_jobs) as f32);
        [
            jobs + 30.0 - people * 0.5,
            (people + self.visitors as f32) * 0.2 - self.shop_jobs as f32,
            people * 0.3 + 40.0 - self.factory_jobs as f32,
        ]
    }
}

impl Building {
    /// Residents or jobs.
    pub fn people(&self) -> i64 {
        let level = self.level.clamp(1, 3) as usize - 1;
        let each = match self.purpose {
            Use::Residential => RESIDENTS[level],
            Use::Commercial => SHOP_JOBS[level],
            Use::Industrial => FACTORY_JOBS[level],
            _ => 0,
        };
        each * self.area()
    }

    fn area(&self) -> i64 {
        (self.size.0 * self.size.1) as i64
    }

    /// How many visitors it has room for.
    pub fn seats(&self) -> i64 {
        match self.purpose {
            Use::Culture => SEATS * self.area() * self.level as i64,
            Use::Landmark(landmark) => landmark.seats(),
            _ => 0,
        }
    }

    /// What it costs the city each month.
    pub fn upkeep(&self) -> i64 {
        match self.purpose {
            Use::Service(service) => service.upkeep(),
            Use::Landmark(landmark) => landmark.upkeep(),
            purpose if purpose.is_public() => 8 * self.area() * self.level as i64,
            _ => 0,
        }
    }
}

impl City {
    pub fn stats(&self) -> Stats {
        let mut s = Stats::default();
        let (mut roads, mut taxed, mut stolen) = (0.0f32, 0.0, 0.0);
        for b in self.buildings() {
            match b.purpose {
                public if public.is_public() && !self.is_open(b) => {}
                Use::Residential => s.residents += b.people(),
                Use::Commercial => s.shop_jobs += b.people(),
                Use::Industrial => s.factory_jobs += b.people(),
                Use::Government => s.offices += 1,
                Use::Culture | Use::Landmark(_) => s.visitors += b.seats(),
                Use::Civic | Use::Service(_) => {}
            }
            s.public_upkeep += b.upkeep();
            let (people, value) = (b.people() as f32, self.land_value(b.origin));
            taxed += people * (TAX_BY_VALUE.0 + TAX_BY_VALUE.1 * value);
            let crime = self.crime(b.origin);
            if b.purpose == Use::Commercial {
                stolen += people * crime * THEFT;
            }
            if b.purpose == Use::Residential {
                s.pollution += people * self.pollution(b.origin);
                s.crime += people * crime;
                s.land_value += people * value;
            }
        }
        for average in [&mut s.pollution, &mut s.crime, &mut s.land_value] {
            *average /= s.residents.max(1) as f32;
        }
        s.stolen = stolen as i64;
        s.loan = self.loan().map_or(0, |loan| loan.payment());
        s.jammed = self.life.jammed;
        s.visitors = s.visitors.min(s.residents / 8);
        s.fair_tax = FAIR_TAX + s.offices.min(s.residents / PEOPLE_PER_OFFICE).min(MOST_OFFICES) as u8;
        for tile in &self.tiles {
            let Cover::Road(road) = tile.cover else { continue };
            roads += road.upkeep() * if tile.ground == Ground::Water { 3.75 } else { 1.0 };
        }
        // The entrances are roads already.
        let below = |t: &Tunnel| (t.length() - 2) as f32 * tunnel::UPKEEP;
        roads += self.tunnels().iter().map(below).sum::<f32>();
        s.recovered = self.has_recovered(s.residents);
        s.coverage = self.coverage();
        let (mut gaps, abroad) = (s.gaps(), self.trade(&mut s));
        (0..3).for_each(|i| gaps[i] += abroad[i]);
        let size = 40.0 + s.residents as f32 * 0.06;
        let mood = (s.fair_tax as f32 - self.tax as f32) * 0.09;
        s.demand = gaps.map(|gap| ((gap / size).clamp(-1.0, 1.0) + mood).clamp(-1.0, 1.0));
        // Jams keep everybody away, but only so far. Those who are here stay.
        for (demand, weight) in s.demand.iter_mut().zip(JAMS_DETER) {
            *demand = (*demand - weight * s.jammed).max(demand.min(-0.1));
        }
        // People do not move to a city that has outgrown its services.
        let needed = Service::ALL.into_iter().filter(|n| s.residents >= n.needed_at());
        let lacking: f32 = needed.map(|n| 1.0 - s.coverage[n as usize]).sum();
        // They do not leave because of it either, so this never pushes demand far below zero.
        s.demand[0] = (s.demand[0] - 0.07 * lacking).max(s.demand[0].min(-0.1));
        s.income = (taxed * self.tax as f32 / 20.0) as i64;
        s.road_upkeep = roads.round() as i64;
        s.upkeep = s.road_upkeep + s.public_upkeep;
        for p in footprint(Pos::new(0, 0), (self.width, self.height)) {
            let Some(tile) = self.tile(p) else { continue };
            let slot = match (tile.zone, tile.cover) {
                (_, Cover::Road(_) | Cover::Building(_)) => continue,
                (Some(Use::Residential), _) => 0,
                (Some(Use::Commercial), _) => 1,
                (Some(Use::Industrial), _) => 2,
                _ => continue,
            };
            s.vacant[slot] += self.has_road(p, (1, 1)) as i64;
        }
        s
    }

    /// Lets one day pass and tells what changed.
    pub fn tick(&mut self, designs: &[Design]) -> Vec<Change> {
        let mut changes = Vec::new();
        self.day += 1;
        self.refresh();
        let stats = self.stats();
        if self.day.is_multiple_of(DAYS_PER_MONTH) {
            self.funds += stats.balance();
            self.pay_instalment();
            if self.history.len() == LONGEST_HISTORY {
                self.history.remove(0);
            }
            let jobs = stats.shop_jobs + stats.factory_jobs;
            self.history.push(Month { residents: stats.residents, jobs, funds: self.funds });
        }
        self.burn(stats.residents, &mut changes);
        self.suffer(&stats, &mut changes);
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
            _ => return,
        }];
        let luck = self.chance();
        let missing = self.missing(p, zone, stats.residents).len();
        let appeal = (self.appeal(p, zone) - 0.1 * missing as f32).max(0.05);
        // Nobody builds a tower where there is no fire engine or school.
        let looked_after = missing == 0;
        let highest = match stats.residents {
            n if n >= LEVEL_AT[2] && appeal > APPEAL_FOR[2] && looked_after => 3,
            n if n >= LEVEL_AT[1] && appeal > APPEAL_FOR[1] => 2,
            _ => 1,
        };
        if let Cover::Building(id) = tile.cover {
            let Some(b) = self.building(id) else { return };
            let (origin, size, level) = (b.origin, b.size, b.level);
            // Nobody renovates a burning house.
            if self.is_burning(b) {
                return;
            }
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
            let Some((origin, size, facing)) = self.best_lot(p, design, zone, level) else { continue };
            let mut replaced = 0;
            for q in footprint(origin, size) {
                if let Some(Cover::Building(id)) = self.tile(q).map(|t| t.cover) {
                    replaced += self.building(id).map_or(0, Building::people);
                    self.remove(id);
                }
            }
            let seed = self.roll(1 << 16) as u32;
            let building = Building {
                recipe: design.recipe.clone(),
                origin,
                size,
                seed,
                purpose: zone,
                level,
                facing: Some(facing),
            };
            changes.push(Change { at: origin, purpose: zone, people: building.people() - replaced });
            self.place(building);
            return true;
        }
        false
    }

    /// Where a design could stand over `p`, and which way it then looks: at the nearest road. A lot
    /// beside a road beats one further away. Lots that are not square may also lie across.
    fn best_lot(&self, p: Pos, design: &Design, zone: Use, level: u8) -> Option<(Pos, (i32, i32), Facing)> {
        let mut best: Option<(i32, Pos, (i32, i32), Facing)> = None;
        for across in [false, true] {
            let Some(sides) = design.sides(across) else { continue };
            let size = design.lot(across);
            for shift in footprint(Pos::new(0, 0), size) {
                let origin = Pos::new(p.x - shift.x, p.y - shift.y);
                if !self.is_lot(origin, size, zone, level) {
                    continue;
                }
                let (facing, distance) = self.facing_road(origin, size, &sides);
                if best.is_none_or(|(nearest, ..)| distance < nearest) {
                    best = Some((distance, origin, size, facing));
                }
            }
        }
        best.map(|(_, origin, size, facing)| (origin, size, facing))
    }

    /// The side of a lot with the nearest road straight ahead, of those it may face, and how far that
    /// road is. Of sides as near as each other, those that show on screen win. Without a road straight
    /// ahead, the side that shows best, and a distance beyond any road.
    pub fn facing_road(&self, origin: Pos, size: (i32, i32), sides: &[Facing]) -> (Facing, i32) {
        const SHOWN_FIRST: [Facing; 4] = [Facing::South, Facing::East, Facing::North, Facing::West];
        let ahead = |side: Facing, distance: i32| {
            let (dx, dy) = side.step();
            // The row of tiles `distance` beyond that side of the lot.
            let start = Pos::new(
                if dx > 0 { origin.x + size.0 - 1 + distance } else { origin.x + dx * distance },
                if dy > 0 { origin.y + size.1 - 1 + distance } else { origin.y + dy * distance },
            );
            let length = if dx == 0 { (size.0, 1) } else { (1, size.1) };
            footprint(start, length).any(|q| self.is_road(q))
        };
        let allowed = SHOWN_FIRST.into_iter().filter(|side| sides.contains(side));
        let near = |side: Facing| (1..=2).find(|d| ahead(side, *d)).unwrap_or(3);
        allowed
            .map(|side| (side, near(side)))
            .min_by_key(|(_, distance)| *distance)
            .unwrap_or((Facing::South, 3))
    }

    /// Whether all of this land has the right zone, a road, and nothing as dense already.
    fn is_lot(&self, origin: Pos, size: (i32, i32), zone: Use, level: u8) -> bool {
        self.has_road(origin, size)
            && self.lot_level(origin, size).is_some()
            && footprint(origin, size).all(|p| {
                self.tile(p).is_some_and(|t| {
                    let free = match t.cover {
                        Cover::Empty | Cover::Trees => true,
                        Cover::Road(_) => false,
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

    pub(crate) fn roll(&mut self, sides: usize) -> usize {
        self.dice = self.dice.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.dice;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) % sides as u64) as usize
    }

    pub(crate) fn chance(&mut self) -> f32 {
        self.roll(1 << 20) as f32 / (1 << 20) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, DisasterKind, Landmark, Road};

    fn designs() -> Vec<Design> {
        let mut all = Vec::new();
        for purpose in [Use::Residential, Use::Commercial, Use::Industrial] {
            for (level, size) in [(1, (1, 1)), (1, (2, 1)), (2, (1, 1)), (3, (2, 2))] {
                all.push(Design {
                    recipe: format!("{purpose:?}{level}"),
                    purpose,
                    size,
                    level,
                    front: Facing::South,
                });
            }
        }
        all
    }

    /// Streets every five tiles, homes on the left, then shops, then industry.
    fn town(blocks: i32) -> City {
        let side = blocks * 5 + 1;
        let mut city = City::flat(side, side);
        if blocks > 8 {
            city.set_funds(100_000);
        }
        for p in footprint(Pos::new(0, 0), (side, side)) {
            let zone = match p.x * 10 / side {
                0..=5 => Use::Residential,
                6..=7 => Use::Commercial,
                _ => Use::Industrial,
            };
            let street = p.x % 5 == 0 || p.y % 5 == 0;
            city.apply(if street { Command::Road(Road::Street, p) } else { Command::Zone(p, zone) }).unwrap();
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
        assert!(city.stats().residents > after.residents, "{:?}", city.stats());
        assert!(city.funds() > funds);
        assert!(city.buildings().any(|b| b.level > 1), "nothing dense was built");
    }

    /// A building beside a road looks at it.
    #[test]
    fn grown_buildings_face_their_road() {
        let mut city = town(4);
        pass(&mut city, 720);
        let mut beside = 0;
        for b in city.buildings() {
            let facing = b.facing.expect("grown buildings turn");
            let sides =
                if b.size.0 == b.size.1 { Facing::ALL.to_vec() } else { vec![facing, facing.turned(2)] };
            if city.facing_road(b.origin, b.size, &sides).1 == 1 {
                beside += 1;
                assert_eq!(city.facing_road(b.origin, b.size, &[facing]).1, 1, "{b:?}");
            }
        }
        assert!(beside > 20, "{beside}");
    }

    #[test]
    fn a_lot_across_its_road_turns_on_its_side() {
        let mut city = City::flat(9, 9);
        for y in 0..9 {
            city.apply(Command::Road(Road::Street, Pos::new(4, y))).unwrap();
        }
        let long = &designs()[1];
        assert_eq!((long.size, long.lot(true)), ((2, 1), (1, 2)));
        assert_eq!(long.sides(false).unwrap(), [Facing::North, Facing::South]);
        assert_eq!(long.sides(true).unwrap(), [Facing::East, Facing::West]);
        assert_eq!(city.facing_road(Pos::new(5, 2), (1, 2), &long.sides(true).unwrap()), (Facing::West, 1));
        assert_eq!(city.facing_road(Pos::new(1, 2), (2, 1), &Facing::ALL), (Facing::East, 2));
        assert_eq!(city.facing_road(Pos::new(5, 2), (2, 1), &long.sides(false).unwrap()), (Facing::South, 3));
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
        // Each leaves by chance, so the last may take years.
        pass(&mut city, 3600);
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
    #[ignore = "prints how full the roads are and how people live, for tuning"]
    fn life_balance() {
        for blocks in [4, 6, 8, 12] {
            let mut city = town(blocks);
            pass(&mut city, 720);
            endow(&mut city, &Service::ALL.map(Use::Service));
            let designs = designs();
            let (mut fires, mut lost) = (0, 0);
            for _ in 0..2160 {
                let burning: Vec<Pos> = city.fires().iter().map(|f| f.at).collect();
                let changes = city.tick(&designs);
                fires += city.fires().iter().filter(|f| !burning.contains(&f.at)).count();
                lost += changes.iter().filter(|c| c.people < 0 && burning.contains(&c.at)).count();
            }
            print!("{fires} fires in 6 years, {lost} lost, ");
            city.refresh();
            let everywhere = || footprint(Pos::new(0, 0), (city.width(), city.height()));
            let mut roads: Vec<f32> =
                everywhere().filter(|p| city.is_road(*p)).map(|p| city.traffic(p)).collect();
            roads.sort_by(f32::total_cmp);
            let at = |share: f32| roads[((roads.len() - 1) as f32 * share) as usize];
            let s = city.stats();
            let started = std::time::Instant::now();
            for _ in 0..20 {
                city.stale = true;
                city.refresh();
            }
            print!("{:.2} ms, ", started.elapsed().as_secs_f64() * 50.0);
            println!(
                "{blocks} blocks: {} people, {} a month, stolen {}, roads {:.2} {:.2} {:.2} {:.2}, jammed {:.2}, \
                 smoke {:.2}, crime {:.2}, value {:.2}, demand {:?}",
                s.residents,
                s.balance(),
                s.stolen,
                at(0.5),
                at(0.8),
                at(0.95),
                at(1.0),
                s.jammed,
                s.pollution,
                s.crime,
                s.land_value,
                s.demand
            );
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
            city.apply(Command::Road(Road::Street, Pos::new(x, 10))).unwrap();
            city.apply(Command::Road(Road::Street, Pos::new(x, 20))).unwrap();
        }
        for y in 11..20 {
            city.apply(Command::Road(Road::Street, Pos::new(5, y))).unwrap();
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
    #[ignore = "prints how many days a small town needs for its first goals, for choosing the speed"]
    fn first_goals() {
        for seed in 1..=6 {
            let mut city = town(4);
            city.dice = seed;
            let designs = designs();
            let mut reached = Vec::new();
            for goal in [1, 50, 150, 300, 900] {
                while city.stats().residents < goal && city.day() < 3600 {
                    city.tick(&designs);
                }
                reached.push((goal, city.day()));
            }
            println!("people and days: {reached:?}");
        }
    }

    #[test]
    fn reported_changes_add_up() {
        let mut city = town(4);
        let designs = designs();
        let changes: Vec<Change> = (0..900).flat_map(|_| city.tick(&designs)).collect();
        let homes = changes.iter().filter(|c| c.purpose == Use::Residential);
        assert_eq!(homes.map(|c| c.people).sum::<i64>(), city.stats().residents);
    }

    /// Bulldozes the middle of a town and builds these there, with money to spare.
    /// Where `endow` puts its buildings.
    fn endowed_lot(i: usize) -> Pos {
        Pos::new(11 + 2 * (i as i32 % 2), 11 + 2 * (i as i32 / 2))
    }

    /// Clears the land for `count` buildings from `endow`.
    fn clear_for_endowment(city: &mut City, count: usize) {
        for p in (0..count).flat_map(|i| footprint(endowed_lot(i), (2, 2))) {
            let _ = city.apply(Command::Bulldoze(p));
        }
    }

    fn endow(city: &mut City, purposes: &[Use]) {
        city.set_funds(100_000);
        clear_for_endowment(city, purposes.len());
        for (i, &purpose) in purposes.iter().enumerate() {
            let origin = endowed_lot(i);
            let recipe = "s".into();
            let building =
                Building { recipe, origin, size: (2, 2), seed: 0, purpose, level: 1, facing: None };
            city.apply(Command::Build(building)).unwrap();
        }
    }

    #[test]
    fn government_makes_higher_taxes_acceptable_once_the_city_is_large() {
        let mut city = town(3);
        endow(&mut city, &[Use::Government; 4]);
        assert_eq!((city.stats().offices, city.stats().fair_tax), (4, 7), "nobody lives here yet");
        let mut city = town(8);
        pass(&mut city, 1080);
        // Whatever stood there leaves first, so only the government makes a difference.
        clear_for_endowment(&mut city, 4);
        let before = city.stats();
        assert!((1000..2000).contains(&before.residents) && before.fair_tax == 7, "{before:?}");
        endow(&mut city, &[Use::Government; 4]);
        let after = city.stats();
        assert_eq!(after.fair_tax, 8, "one for every thousand people");
        assert!(after.demand[1] > before.demand[1], "{before:?} {after:?}");
    }

    #[test]
    fn culture_brings_visitors_to_the_shops() {
        let grow = |purposes: &[Use]| {
            let mut city = town(6);
            pass(&mut city, 720);
            endow(&mut city, &[&Service::ALL.map(Use::Service)[..], purposes].concat());
            pass(&mut city, 2160);
            city.stats()
        };
        let (plain, cultured) = (grow(&[]), grow(&[Use::Culture; 4]));
        println!("plain {plain:?}\ncultured {cultured:?}");
        assert_eq!((plain.visitors, cultured.visitors), (0, 160));
        assert!(cultured.shop_jobs > plain.shop_jobs && cultured.residents > plain.residents);
        assert!(cultured.balance() > plain.balance(), "it must pay off");
    }

    #[test]
    #[ignore = "prints what culture is worth, against parks of the same size, over several seeds"]
    fn culture_balance() {
        for (name, purpose) in
            [("nothing", None), ("parks", Some(Use::Civic)), ("culture", Some(Use::Culture))]
        {
            let grown: Vec<(i64, i64)> = std::thread::scope(|s| {
                let grow = |seed| {
                    let mut city = town(6);
                    city.dice = seed;
                    pass(&mut city, 720);
                    let mut all = Service::ALL.map(Use::Service).to_vec();
                    all.extend([purpose; 4].into_iter().flatten());
                    endow(&mut city, &all);
                    pass(&mut city, 2160);
                    (city.stats().residents, city.stats().balance())
                };
                let runs: Vec<_> = (1..=8).map(|seed| s.spawn(move || grow(seed))).collect();
                runs.into_iter().map(|r| r.join().unwrap()).collect()
            });
            let mean = |pick: fn(&(i64, i64)) -> i64| grown.iter().map(pick).sum::<i64>() / 8;
            println!("{name}: {} people, {} a month, {grown:?}", mean(|g| g.0), mean(|g| g.1));
        }
    }

    #[test]
    #[ignore = "prints what landmarks and wider roads are worth, over several seeds"]
    fn road_and_landmark_balance() {
        let all_roads = |city: &City| -> Vec<Pos> {
            footprint(Pos::new(0, 0), (city.width(), city.height())).filter(|p| city.is_road(*p)).collect()
        };
        let widen = |city: &mut City, road: Road, from: f32| {
            city.refresh();
            for p in all_roads(city).into_iter().filter(|p| city.traffic(*p) >= from).collect::<Vec<_>>() {
                let _ = city.apply(Command::Road(road, p));
            }
        };
        let grow = |name: &str, seed| {
            let mut city = town(10);
            city.dice = seed;
            pass(&mut city, 720);
            endow(&mut city, &Service::ALL.map(Use::Service));
            for year in 0..8 {
                city.set_funds(1_000_000);
                match name {
                    "landmark" if year == 2 => {
                        city.grant_landmarks();
                        endow(
                            &mut city,
                            &[
                                Service::ALL.map(Use::Service).to_vec(),
                                vec![Use::Landmark(Landmark::TvTower)],
                            ]
                            .concat(),
                        );
                    }
                    "avenues" => widen(&mut city, Road::Avenue, 0.0),
                    "widened" => widen(&mut city, Road::Avenue, 0.9),
                    "highways" => widen(&mut city, Road::Highway, 0.0),
                    _ => {}
                }
                pass(&mut city, 360);
            }
            city.stats()
        };
        std::thread::scope(|s| {
            for name in ["nothing", "landmark", "avenues", "widened", "highways"] {
                let runs: Vec<_> = (1..=8).map(|seed| s.spawn(move || grow(name, seed))).collect();
                let all: Vec<Stats> = runs.into_iter().map(|r| r.join().unwrap()).collect();
                let mean = |pick: fn(&Stats) -> f32| all.iter().map(pick).sum::<f32>() / 8.0;
                println!(
                    "{name}: {:.0} people, {:.0} a month, roads {:.0}, jammed {:.2}, smoke {:.2}, value {:.2}",
                    mean(|s| s.residents as f32),
                    mean(|s| s.balance() as f32),
                    mean(|s| s.road_upkeep as f32),
                    mean(|s| s.jammed),
                    mean(|s| s.pollution),
                    mean(|s| s.land_value),
                );
            }
        });
    }

    #[test]
    #[ignore = "prints what disasters take and how long the city needs to recover, over several seeds"]
    fn disaster_balance() {
        let strike = |kind: DisasterKind, rebuilds: bool, seed| {
            let mut city = town(10);
            // A river through the middle, crossed by the streets.
            for p in footprint(Pos::new(22, 0), (3, 51)) {
                let _ = city.apply(Command::Bulldoze(p));
                let i = city.index(p).unwrap();
                city.tiles[i].ground = crate::Ground::Water;
                city.tiles[i].zone = None;
                if p.y % 5 == 0 {
                    let _ = city.apply(Command::Road(Road::Street, p));
                }
            }
            city.dice = seed;
            pass(&mut city, 720);
            endow(&mut city, &Service::ALL.map(Use::Service));
            pass(&mut city, 1440);
            assert!(city.threaten(kind));
            let mut last = *city.disaster().unwrap();
            let designs = designs();
            while let Some(d) = city.disaster().copied() {
                last = d;
                city.tick(&designs);
            }
            let after = city.stats().residents;
            let broken: Vec<Pos> = city.broken_roads().collect();
            if rebuilds {
                broken.iter().for_each(|p| city.apply(Command::Road(Road::Street, *p)).unwrap());
            }
            let mut days = 0;
            while !city.stats().recovered && days < 1800 {
                city.tick(&designs);
                days += 1;
            }
            (last.residents, last.lost, broken.len(), after, days)
        };
        std::thread::scope(|s| {
            for (kind, rebuilds) in DisasterKind::ALL.into_iter().flat_map(|k| [(k, true), (k, false)]) {
                let runs: Vec<_> =
                    (1..=8).map(|seed| s.spawn(move || strike(kind, rebuilds, seed))).collect();
                let all: Vec<_> = runs.into_iter().map(|r| r.join().unwrap()).collect();
                println!(
                    "{kind:?}, roads rebuilt {rebuilds}: before, lost, broken roads, after, days to recover: {all:?}"
                );
            }
        });
    }

    #[test]
    fn visitors_need_a_city_to_visit() {
        let mut city = town(3);
        endow(&mut city, &[Use::Culture; 4]);
        assert_eq!(city.stats().visitors, 0);
        pass(&mut city, 360);
        let s = city.stats();
        assert_eq!(s.visitors, (s.residents / 8).min(160));
        assert!(s.visitors > 0);
    }

    /// Services have to be worth their money: with them, the same town ends up larger and denser.
    #[test]
    fn services_let_a_city_outgrow_one_without_them() {
        let grow = |with_services: bool| {
            let mut city = town(6);
            pass(&mut city, 720);
            if with_services {
                endow(&mut city, &Service::ALL.map(Use::Service));
            }
            pass(&mut city, 2160);
            let towers = city.buildings().filter(|b| b.level == 3).count();
            (city.stats(), towers)
        };
        let ((without, no_towers), (with, towers)) = (grow(false), grow(true));
        println!("without {without:?} {no_towers}\nwith {with:?} {towers}");
        assert!(with.residents > without.residents * 5 / 4);
        assert!(towers > no_towers);
        assert!(with.income - with.upkeep > without.income - without.upkeep, "they must pay off");
        assert!(without.residents > 500, "a city without services stagnates, it does not collapse");
    }
}
