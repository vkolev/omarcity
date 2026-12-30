//! Droughts, floods and tornados. They come at random, but rarely and never without a warning, and take
//! only a small part of the city. What is lost keeps its zone, so it can grow back.

use crate::growth::Change;
use crate::{Building, City, Cover, Ground, NEIGHBOURS, Pos, Road, Stats, Use, footprint, noise_hash};
use std::collections::VecDeque;

/// At least this long passes after one disaster, or the founding of the city, before the next.
pub const QUIET_DAYS: u32 = 10 * 360;
/// Chance per day after that, so that nobody can tell when: about three more years.
const CHANCE: f32 = 1.0 / 1080.0;
/// Smaller towns are left alone.
const FROM_PEOPLE: i64 = 1_000;
/// Days between the warning and the disaster.
pub const WARNING: i32 = 60;
/// The most people that may lose their homes or jobs, as a share of all.
const WORST: f32 = 0.05;
/// What the state pays the city for each of them.
const AID: i64 = 25;
/// Days that a damaged public building stays closed.
const REPAIRS: u8 = 60;
/// How much more often fires break out and spread in a drought.
pub(crate) const DRY: (f32, f32) = (12.0, 2.0);
/// How far a flood comes from its middle and from the shore, in tiles.
const FLOOD_WIDTH: f32 = 14.0;
const FLOOD_REACH: i32 = 4;
/// Chance per day for a building that stands in water.
const WASHED_AWAY: f32 = 0.03;
/// From one end of its path to the other, in tiles.
const TORNADO_PATH: f32 = 30.0;
const TORNADO_WIDTH: f32 = 1.8;
/// How much less likely a tornado breaks something for every tile that it stays away. Nothing right below it
/// is safe.
const PER_TILE_AWAY: f32 = 0.35;
/// Roads stand a flood better: this much of the chance of a building.
const ROADS_WASHED_AWAY: f32 = 0.5;
/// At most this share of all roads lies broken at once, but a village may lose a few as well.
const MOST_BROKEN: (usize, usize) = (20, 6);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DisasterKind {
    Drought,
    Flood,
    Tornado,
}

impl DisasterKind {
    pub const ALL: [DisasterKind; 3] = [DisasterKind::Drought, DisasterKind::Flood, DisasterKind::Tornado];

    /// Days that it lasts, after the warning.
    pub fn length(self) -> i32 {
        [120, 45, 60][self as usize]
    }
}

/// The one that is coming or raging. There is never more than one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Disaster {
    pub kind: DisasterKind,
    /// The middle of a flood, or where a tornado begins. Means nothing in a drought.
    pub from: Pos,
    /// Where a tornado ends.
    pub to: Pos,
    /// Days since it began. Negative during the warning.
    pub days: i32,
    /// People who have lost their home or their job so far, and how many more may.
    pub lost: i64,
    pub(crate) spare: i64,
    /// Residents before it came.
    pub(crate) residents: i64,
}

impl Disaster {
    pub fn is_raging(&self) -> bool {
        self.days >= 0
    }

    /// What the state pays when it is over.
    pub fn aid(&self) -> i64 {
        self.lost * AID
    }

    /// The middle of a tornado, in tiles, this many days after it began. It wanders to both sides and is
    /// sometimes faster, but passes the building it was aimed at halfway. Follows from where it begins and ends,
    /// so there is nothing more to save.
    pub fn path(&self, days: f32) -> (f32, f32) {
        let t = (days / self.kind.length() as f32).clamp(0.0, 1.0);
        let (dx, dy) = ((self.to.x - self.from.x) as f32, (self.to.y - self.from.y) as f32);
        let length = dx.hypot(dy).max(1.0);
        let seed = noise_hash(self.from.x, self.from.y, noise_hash(self.to.x, self.to.y, 0));
        // All waves are at zero in the middle. Each has its own size, in tiles.
        let wave = |n: u32, size: f32| {
            let share = (noise_hash(n as i32, 0, seed) % 1000) as f32 / 500.0 - 1.0;
            // Never close to zero, or some paths would be straight.
            let share = share.signum() * (0.4 + 0.6 * share.abs());
            size * share * (n as f32 * t * std::f32::consts::TAU).sin()
        };
        let aside = (wave(1, 4.0) + wave(2, 2.5) + wave(3, 1.2)) / length;
        let along = t + wave(4, 0.7) / length;
        (
            self.from.x as f32 + 0.5 + dx * along - dy * aside,
            self.from.y as f32 + 0.5 + dy * along + dx * aside,
        )
    }

    /// How far the water has come from the shore: it rises, stays for a while and goes back.
    fn water_reach(&self) -> i32 {
        let left = self.kind.length() - self.days;
        (self.days / 4 + 1).min(left / 4 + 1).min(FLOOD_REACH)
    }
}

/// The last disaster that is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Past {
    /// When it ended.
    pub day: u32,
    /// Residents before it came.
    pub residents: i64,
}

/// A public building under repair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repair {
    /// Origin of the building.
    pub at: Pos,
    /// Days until it opens again.
    pub days: u8,
}

/// Rubble on land that is empty again, or in the water below a bridge that is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ruin {
    pub at: Pos,
    /// The road that was here, or `None` for a building.
    pub road: Option<Road>,
}

impl City {
    pub fn ruin(&self, p: Pos) -> Option<Ruin> {
        self.ruins.iter().copied().find(|r| r.at == p)
    }

    /// Broken roads that nobody has built again. Buildings come back by themselves.
    pub fn broken_roads(&self) -> impl Iterator<Item = Pos> {
        self.ruins.iter().filter(|r| r.road.is_some()).map(|r| r.at)
    }

    fn break_road(&mut self, p: Pos) {
        let Some(road) = self.road(p) else { return };
        let (one_in, few) = MOST_BROKEN;
        let roads = self.tiles.iter().filter(|t| matches!(t.cover, Cover::Road(_))).count();
        // A tunnel is safe inside its hill.
        if self.tunnel_at(p).is_none() && self.broken_roads().count() < (roads / one_in).max(few) {
            self.set_cover(p, Cover::Empty);
            self.ruins.push(Ruin { at: p, road: Some(road) });
        }
    }

    pub fn disaster(&self) -> Option<&Disaster> {
        self.disaster.as_ref()
    }

    /// Days until a public building opens again after a disaster, or `None` if it is open.
    pub fn repair(&self, b: &Building) -> Option<u8> {
        self.repairs.iter().find(|r| r.at == b.origin).map(|r| r.days)
    }

    pub(crate) fn is_open(&self, b: &Building) -> bool {
        self.repairs.is_empty() || self.repair(b).is_none()
    }

    pub(crate) fn is_dry(&self) -> bool {
        self.disaster.is_some_and(|d| d.kind == DisasterKind::Drought && d.is_raging() && d.spare > 0)
    }

    /// Whether the city has as many people again as before its last disaster.
    pub(crate) fn has_recovered(&self, residents: i64) -> bool {
        self.disaster.is_none() && self.past.is_some_and(|past| residents >= past.residents)
    }

    /// Land under water now. Raised land stays dry and holds the water back, like a dike.
    pub fn flooded(&self) -> Vec<Pos> {
        match self.disaster.filter(|d| d.kind == DisasterKind::Flood && d.is_raging()) {
            Some(d) => self.under_water(Some(d.from), d.water_reach()),
            None => Vec::new(),
        }
    }

    fn under_water(&self, middle: Option<Pos>, reach: i32) -> Vec<Pos> {
        let mut far = vec![i32::MAX; self.tiles.len()];
        let mut next = VecDeque::new();
        let near =
            |p: Pos| middle.is_none_or(|m| ((p.x - m.x) as f32).hypot((p.y - m.y) as f32) <= FLOOD_WIDTH);
        for (i, p) in footprint(Pos::new(0, 0), (self.width, self.height)).enumerate() {
            if self.tiles[i].ground == Ground::Water && near(p) {
                far[i] = 0;
                next.push_back(p);
            }
        }
        let mut wet = Vec::new();
        while let Some(p) = next.pop_front() {
            let distance = far[self.index(p).expect("only tiles are added")] + 1;
            if distance > reach {
                break;
            }
            for (_, dx, dy) in NEIGHBOURS {
                let q = Pos::new(p.x + dx, p.y + dy);
                let Some(i) = self.index(q).filter(|i| far[*i] == i32::MAX) else { continue };
                if near(q) && self.surface(q).is_some_and(|corners| corners == [0; 4]) {
                    far[i] = distance;
                    wet.push(q);
                    next.push_back(q);
                }
            }
        }
        wet
    }

    /// Announces a disaster. False if there is one already, or nothing for it to hit.
    pub fn threaten(&mut self, kind: DisasterKind) -> bool {
        if self.disaster.is_some() {
            return false;
        }
        let Some((from, to)) = self.aim(kind) else { return false };
        let stats = self.stats();
        let spare = (stats.people_and_jobs() as f32 * WORST) as i64;
        let residents = stats.residents;
        self.disaster = Some(Disaster { kind, from, to, days: -WARNING, lost: 0, spare, residents });
        true
    }

    /// Chooses the place: somewhere near a building, or there would be nothing to see.
    fn aim(&mut self, kind: DisasterKind) -> Option<(Pos, Pos)> {
        let targets: Vec<Pos> = match kind {
            DisasterKind::Flood => {
                let built = |p: &Pos| matches!(self.tile(*p).map(|t| t.cover), Some(Cover::Building(_)));
                self.under_water(None, FLOOD_REACH).into_iter().filter(built).collect()
            }
            _ => self.buildings().map(|b| b.origin).collect(),
        };
        if targets.is_empty() {
            return None;
        }
        let target = targets[self.roll(targets.len())];
        if kind != DisasterKind::Tornado {
            return Some((target, target));
        }
        let angle = self.chance() * std::f32::consts::TAU;
        let half = |way: f32| (way * TORNADO_PATH / 2.0).round() as i32;
        let (dx, dy) = (half(angle.cos()), half(angle.sin()));
        Some((Pos::new(target.x - dx, target.y - dy), Pos::new(target.x + dx, target.y + dy)))
    }

    /// Counts what a disaster took.
    pub(crate) fn mourn(&mut self, people: i64) {
        if let Some(d) = &mut self.disaster {
            d.lost += people;
            d.spare -= people;
        }
    }

    /// Lets one day of a disaster pass, or decides whether one is coming.
    pub(crate) fn suffer(&mut self, stats: &Stats, changes: &mut Vec<Change>) {
        if !self.repairs.is_empty() {
            let before = self.repairs.len();
            self.repairs.iter_mut().for_each(|r| r.days = r.days.saturating_sub(1));
            let mut repairs = std::mem::take(&mut self.repairs);
            // Torn down buildings need none.
            repairs.retain(|r| r.days > 0 && self.building_on(r.at).is_some_and(|(_, b)| b.origin == r.at));
            self.repairs = repairs;
            self.stale |= self.repairs.len() < before;
        }
        let Some(d) = &mut self.disaster else {
            let quiet_since = self.past.map_or(0, |past| past.day);
            let is_quiet = self.day.saturating_sub(quiet_since) >= QUIET_DAYS;
            if is_quiet && stats.residents >= FROM_PEOPLE && self.chance() < CHANCE {
                let first = self.roll(DisasterKind::ALL.len());
                // A town far from water is never flooded, and gets something else.
                let _ = (0..3).any(|n| self.threaten(DisasterKind::ALL[(first + n) % 3]));
            }
            return;
        };
        d.days += 1;
        let now = *d;
        if now.days >= now.kind.length() {
            self.funds += now.aid();
            self.past = Some(Past { day: self.day, residents: now.residents });
            self.disaster = None;
            return;
        }
        if !now.is_raging() {
            return;
        }
        let hit: Vec<(Pos, f32)> = match now.kind {
            // Fires do the damage, see `fire.rs`.
            DisasterKind::Drought => return,
            DisasterKind::Flood => self.flooded().into_iter().map(|p| (p, WASHED_AWAY)).collect(),
            DisasterKind::Tornado => {
                let [before, here, next] = [-1, 0, 1].map(|n| now.path((now.days + n) as f32));
                let corner = Pos::new(here.0 as i32 - 2, here.1 as i32 - 2);
                // Everything is hit once, on the day the tornado is closest. Later would look as if the
                // damage came by itself.
                let below = |p: Pos| {
                    let away =
                        |from: (f32, f32)| (p.x as f32 + 0.5 - from.0).hypot(p.y as f32 + 0.5 - from.1);
                    let near = away(here);
                    let is_closest = near <= away(before) && near < away(next);
                    (near <= TORNADO_WIDTH && is_closest && self.tile(p).is_some())
                        .then_some((p, 1.0 - PER_TILE_AWAY * near))
                };
                footprint(corner, (5, 5)).filter_map(below).collect()
            }
        };
        self.damage(&hit, now.kind == DisasterKind::Tornado, changes);
    }

    fn damage(&mut self, hit: &[(Pos, f32)], is_storm: bool, changes: &mut Vec<Change>) {
        let mut origins: Vec<(u32, Pos, f32)> = Vec::new();
        for (p, risk) in hit {
            match self.building_on(*p) {
                // Large ones are hit once a day, not once for each tile.
                Some((id, b)) if origins.iter().all(|o| o.0 != id) => origins.push((id, b.origin, *risk)),
                Some(_) => {}
                None if self.is_road(*p) => {
                    let strength = if is_storm { 1.0 } else { ROADS_WASHED_AWAY };
                    if self.chance() < strength * risk {
                        self.break_road(*p);
                    }
                }
                None => {
                    let is_wood = self.tile(*p).is_some_and(|t| t.cover == Cover::Trees);
                    if is_storm && is_wood && self.chance() < *risk {
                        self.set_cover(*p, Cover::Empty);
                    }
                }
            }
        }
        for (id, at, risk) in origins {
            if self.chance() >= risk {
                continue;
            }
            let Some(b) = self.building(id) else { continue };
            let (purpose, people, size) = (b.purpose, b.people(), b.size);
            if purpose.is_public() {
                if self.is_open(b) && purpose != Use::Civic {
                    self.repairs.push(Repair { at, days: REPAIRS });
                    self.stale = true;
                }
            } else if self.disaster.is_some_and(|d| d.spare >= people) {
                self.mourn(people);
                changes.push(Change { at, purpose, people: -people });
                self.remove(id);
                self.ruins.extend(footprint(at, size).map(|at| Ruin { at, road: None }));
            }
        }
    }

    /// Whether what is known about disasters can be true. Saves may have been edited.
    pub(crate) fn disasters_are_sound(&self) -> bool {
        let is_empty = |p| self.tile(p).is_some_and(|t| t.cover == Cover::Empty);
        self.past.is_none_or(|past| past.day <= self.day)
            && self
                .ruins
                .iter()
                .enumerate()
                .all(|(i, r)| is_empty(r.at) && self.ruins[..i].iter().all(|other| other.at != r.at))
            && self.repairs.iter().enumerate().all(|(i, r)| {
                let is_public = |b: &Building| b.origin == r.at && b.purpose.is_public();
                self.building_on(r.at).is_some_and(|(_, b)| is_public(b))
                    && self.repairs[..i].iter().all(|other| other.at != r.at)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Service};

    fn building(x: i32, y: i32, purpose: Use) -> Command {
        let (recipe, origin) = ("a".into(), Pos::new(x, y));
        Command::Build(Building { recipe, origin, size: (1, 1), seed: 0, purpose, level: 1, facing: None })
    }

    /// A lake along the left side, and 24 rows of homes beside it.
    fn by_the_lake() -> City {
        let mut city = City::flat(40, 40);
        city.set_funds(1_000_000);
        for p in footprint(Pos::new(0, 0), (4, 40)) {
            let i = city.index(p).unwrap();
            city.tiles[i].ground = Ground::Water;
        }
        for p in footprint(Pos::new(6, 8), (12, 24)) {
            city.apply(building(p.x, p.y, Use::Residential)).unwrap();
        }
        city.refresh();
        city
    }

    /// Runs one disaster to its end, and returns the most land that was under water.
    fn endure(city: &mut City, kind: DisasterKind) -> (Disaster, usize) {
        assert!(city.threaten(kind) && !city.threaten(kind), "one at a time");
        let (mut last, mut wet) = (*city.disaster().unwrap(), 0);
        while let Some(d) = city.disaster().copied() {
            if !d.is_raging() {
                assert_eq!(d.lost, 0, "nothing happens during the warning");
            }
            (last, wet) = (d, wet.max(city.flooded().len()));
            city.tick(&[]);
        }
        (last, wet)
    }

    #[test]
    fn a_disaster_takes_a_small_part_and_the_state_helps() {
        for kind in DisasterKind::ALL {
            let mut city = by_the_lake();
            let before = city.stats().residents;
            let (d, wet) = endure(&mut city, kind);
            println!("{kind:?}: lost {} of {before}, {wet} tiles wet", d.lost);
            // Fires that burn already when the limit is reached still take their house.
            let worst = if kind == DisasterKind::Drought { 1.5 * WORST } else { WORST };
            assert!(d.lost > 0 && d.lost as f32 <= before as f32 * worst, "{kind:?} {}", d.lost);
            assert!(city.past.is_some() && d.aid() > 0);
            assert_eq!(wet > 0, kind == DisasterKind::Flood);
        }
    }

    #[test]
    fn raised_land_holds_a_flood_back() {
        let mut city = by_the_lake();
        // Along the row between the shore and the homes.
        for y in 0..40 {
            city.set_cover(Pos::new(6, y), Cover::Empty);
        }
        city.buildings
            .iter_mut()
            .filter(|b| b.as_ref().is_some_and(|b| b.origin.x == 6))
            .for_each(|b| *b = None);
        let middle = Pos::new(9, 20);
        assert!(city.under_water(Some(middle), FLOOD_REACH).iter().any(|p| p.x == 7));
        city.apply(Command::Shape(Pos::new(5, 0), (1, 40), true)).unwrap();
        let wet = city.under_water(Some(middle), FLOOD_REACH);
        assert!(wet.is_empty(), "even the foot of the dike is a slope: {wet:?}");
    }

    #[test]
    fn damaged_public_buildings_close_and_open_again() {
        let mut city = by_the_lake();
        city.apply(building(20, 20, Use::Service(Service::School))).unwrap();
        city.disaster = Some(Disaster {
            kind: DisasterKind::Tornado,
            from: Pos::new(5, 20),
            to: Pos::new(35, 20),
            days: 0,
            lost: 0,
            spare: 100,
            residents: 100,
        });
        let school = city.building_on(Pos::new(20, 20)).unwrap().1.clone();
        assert!(city.is_served(Pos::new(18, 20), Service::School));
        while city.repair(&school).is_none() {
            assert!(city.disaster.is_some_and(|d| d.days <= 31), "it passes the middle on day 30");
            city.tick(&[]);
        }
        assert!(!city.is_served(Pos::new(18, 20), Service::School) && city.stats().coverage[2] == 0.0);
        let loaded = City::from_text(&city.to_text()).unwrap();
        assert_eq!((loaded.repairs.clone(), loaded.disaster), (city.repairs.clone(), city.disaster));
        (0..200).for_each(|_| drop(city.tick(&[])));
        assert!(city.repair(&school).is_none() && city.is_served(Pos::new(18, 20), Service::School));
    }

    #[test]
    fn a_tornado_wanders_past_its_target_and_breaks_the_road_below_it_at_once() {
        for n in 0..20 {
            let (from, to) = (Pos::new(5, 10 + n), Pos::new(35, 30 - n));
            let kind = DisasterKind::Tornado;
            let d = Disaster { kind, from, to, days: 0, lost: 0, spare: 0, residents: 0 };
            let steps: Vec<(f32, f32)> = (0..=60).map(|day| d.path(day as f32)).collect();
            assert!((steps[30].0 - 20.5).hypot(steps[30].1 - 20.5) < 0.01);
            let (dx, dy) = ((to.x - from.x) as f32, (to.y - from.y) as f32);
            let aside = |p: &(f32, f32)| ((p.0 - 5.5) * dy - (p.1 - from.y as f32 - 0.5) * dx) / dx.hypot(dy);
            let most = steps.iter().map(|p| aside(p).abs()).fold(0.0, f32::max);
            assert!((1.0..8.0).contains(&most), "{most}");
            for pair in steps.windows(2) {
                let step = (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
                assert!((0.05..1.6).contains(&step), "no standing still, no jumps: {step}");
            }
        }
        let mut city = by_the_lake();
        for x in 18..40 {
            city.apply(Command::Road(Road::Street, Pos::new(x, 20))).unwrap();
        }
        assert!(city.threaten(DisasterKind::Tornado));
        let d = city.disaster.as_mut().unwrap();
        (d.from, d.to, d.days) = (Pos::new(14, 20), Pos::new(44, 20), -1);
        let mut broken = 0;
        while city.disaster.is_some() {
            city.tick(&[]);
            let Some(d) = city.disaster else { break };
            let (x, y) = d.path(d.days as f32);
            for p in city.broken_roads().skip(broken) {
                assert!((p.x as f32 + 0.5 - x).hypot(p.y as f32 + 0.5 - y) <= TORNADO_WIDTH);
            }
            broken = city.broken_roads().count();
        }
        assert!(broken > 0);
    }

    #[test]
    fn storms_break_roads_that_can_be_built_again_for_less() {
        for kind in [DisasterKind::Flood, DisasterKind::Tornado] {
            let mut city = by_the_lake();
            for p in (0..40).flat_map(|y| [Pos::new(3, y), Pos::new(5, y), Pos::new(20, y)]) {
                city.apply(Command::Road(Road::Avenue, p)).unwrap();
            }
            // Always across the roads.
            assert!(city.threaten(kind));
            if let Some(d) = city.disaster.as_mut().filter(|d| d.kind == DisasterKind::Tornado) {
                (d.from, d.to) = (Pos::new(-5, 20), Pos::new(25, 20));
            }
            while city.disaster().is_some() {
                city.tick(&[]);
            }
            let broken: Vec<Pos> = city.broken_roads().collect();
            assert!((1..=6).contains(&broken.len()), "{kind:?} {broken:?}");
            let loaded = City::from_text(&city.to_text()).unwrap();
            assert_eq!(loaded.ruins, city.ruins);
            let p = broken[0];
            assert!(!city.is_road(p) && city.ruin(p).unwrap().road == Some(Road::Avenue));
            let whole =
                Road::Avenue.price() * if city.tile(p).unwrap().ground == Ground::Water { 5 } else { 1 };
            assert_eq!(city.cost(&Command::Road(Road::Avenue, p)), whole / 2);
            city.apply(Command::Road(Road::Avenue, p)).unwrap();
            assert!(city.is_road(p) && city.ruin(p).is_none());
            // Rubble can also be cleared away.
            if let Some(p) = city.ruins.first().map(|r| r.at) {
                city.apply(Command::Bulldoze(p)).unwrap();
                assert!(city.ruin(p).is_none());
            }
        }
    }

    #[test]
    fn ten_years_pass_between_disasters_and_small_towns_have_none() {
        let mut city = by_the_lake();
        let mut began = Vec::new();
        let mut ended = 0;
        for _ in 0..60 * 360 {
            let before = city.disaster.is_some();
            // Only the calendar matters here, not what burns.
            city.day += 1;
            let stats = Stats { residents: 5_000, ..Stats::default() };
            city.suffer(&stats, &mut Vec::new());
            match (before, city.disaster.is_some()) {
                (false, true) => {
                    assert!(city.day - ended >= QUIET_DAYS, "{} after {ended}", city.day);
                    began.push(city.day);
                }
                (true, false) => ended = city.day,
                _ => {}
            }
        }
        assert!((2..=5).contains(&began.len()), "{began:?}");
        let mut village = by_the_lake();
        for _ in 0..60 * 360 {
            village.day += 1;
            village.suffer(&Stats { residents: 999, ..Stats::default() }, &mut Vec::new());
        }
        assert!(village.disaster.is_none() && village.past.is_none());
    }

    #[test]
    fn disasters_are_saved_and_wrong_ones_refused() {
        let mut city = by_the_lake();
        city.threaten(DisasterKind::Tornado);
        (0..70).for_each(|_| drop(city.tick(&[])));
        city.past = Some(Past { day: 3, residents: 90 });
        let text = city.to_text();
        let mut loaded = City::from_text(&text).unwrap();
        assert_eq!((loaded.disaster, loaded.past), (city.disaster, city.past));
        for _ in 0..80 {
            assert_eq!(loaded.tick(&[]), city.tick(&[]));
        }
        assert_eq!(loaded.to_text(), city.to_text());
        let house = city.buildings().next().unwrap().origin;
        let below_a_house = format!("ruin {} {} r", house.x, house.y);
        for wrong in [
            "ruin 99 1 r",
            "past 999999 5",
            "past 3",
            "repair 1 1 5",
            &below_a_house,
            "ruin 30 1 x",
            "disaster X 1 1 1 1 1 1 1 1",
            "disaster F 1",
        ] {
            assert!(City::from_text(&text.replacen("past 3 90", wrong, 1)).is_err(), "{wrong}");
        }
    }
}
