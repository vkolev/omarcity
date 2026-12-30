//! What it is like to live somewhere: traffic, pollution, crime and what the land is worth. All of
//! it follows from what stands on the map, so nothing here has to be saved.

use crate::{Building, City, Cover, Ground, NEIGHBOURS, Pos, Road, Service, Tile, Use, footprint};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Drivers leave in this many waves. Each sees how full the roads are and avoids the worst.
const WAVES: usize = 6;
/// How much longer a full road seems than an empty one.
const DETOUR: f32 = 1.5;
/// The share of residents who drive to work, and who drive to the shops.
const WORKERS: f32 = 0.5;
const SHOPPERS: f32 = 0.2;
/// Deliveries from industry to the shops, for each job.
const DELIVERIES: f32 = 0.2;
/// Smoke of a tile of industry at levels 1 to 3, and of a full road.
const SMOKE: [f32; 3] = [0.75, 0.95, 1.1];
const EXHAUST: f32 = 0.22;
/// How much of it a tile of trees or park takes away around it.
const FILTER: f32 = 0.35;
/// People per tile around a place where crime is as bad as it gets without police.
const CROWDED: f32 = 26.0;
/// What is left of crime where police reach.
const POLICED: f32 = 0.3;
/// Crime starts at the first number of residents and has its full weight at the second.
const CRIME_FROM: (f32, f32) = (300.0, 1500.0);

/// One value for each tile.
#[derive(Clone, Debug, Default)]
pub(crate) struct Life {
    /// Trips a day.
    traffic: Vec<f32>,
    pollution: Vec<f32>,
    crime: Vec<f32>,
    value: Vec<f32>,
    /// What homes like nearby, and the company that shops like.
    pleasant: Vec<f32>,
    lively: Vec<f32>,
    /// What landmarks add for both.
    fame: Vec<f32>,
    /// One bit for each service that reaches the tile.
    served: Vec<u8>,
    /// The share of trips that go through a jam.
    pub(crate) jammed: f32,
}

/// Sums over a square around each tile. Beyond the map there is nothing.
fn around(values: &[f32], width: usize, reach: usize) -> Vec<f32> {
    let height = values.len() / width;
    let mut sums = vec![0.0f64; (width + 1) * (height + 1)];
    for y in 0..height {
        let mut row = 0.0;
        for x in 0..width {
            row += values[y * width + x] as f64;
            sums[(y + 1) * (width + 1) + x + 1] = sums[y * (width + 1) + x + 1] + row;
        }
    }
    let at = |x: usize, y: usize| sums[y * (width + 1) + x];
    let mut out = Vec::with_capacity(values.len());
    for y in 0..height {
        let (top, bottom) = (y.saturating_sub(reach), (y + reach + 1).min(height));
        for x in 0..width {
            let (left, right) = (x.saturating_sub(reach), (x + reach + 1).min(width));
            out.push((at(right, bottom) - at(left, bottom) - at(right, top) + at(left, top)) as f32);
        }
    }
    out
}

/// Spreads values over about five tiles, fading with the distance.
fn spread(values: &[f32], width: usize) -> Vec<f32> {
    around(&around(values, width, 2), width, 3).into_iter().map(|v| v / (25.0 * 12.0)).collect()
}

impl City {
    /// Works everything out again if something was built or torn down. Quick when nothing was.
    pub fn refresh(&mut self) {
        if self.stale {
            self.life = self.live();
            self.stale = false;
        }
    }

    fn look_up(&self, values: &[f32], p: Pos) -> f32 {
        self.index(p).and_then(|i| values.get(i)).copied().unwrap_or(0.0)
    }

    /// How full a road is. From 1 on it is jammed.
    pub fn traffic(&self, p: Pos) -> f32 {
        self.fullness(&self.life, p)
    }

    fn fullness(&self, life: &Life, p: Pos) -> f32 {
        self.road(p).map_or(0.0, |road| self.look_up(&life.traffic, p) / road.capacity())
    }

    /// How bad the traffic is at a place, from 0 to 1: that of the busiest road beside it.
    pub fn jam(&self, p: Pos) -> f32 {
        self.jam_of(&self.life, p)
    }

    /// From 0 to 1.
    pub fn pollution(&self, p: Pos) -> f32 {
        self.look_up(&self.life.pollution, p)
    }

    /// From 0 to 1.
    pub fn crime(&self, p: Pos) -> f32 {
        self.look_up(&self.life.crime, p)
    }

    /// What the land is worth, from 0 to 1. Buildings on dear land pay more taxes.
    pub fn land_value(&self, p: Pos) -> f32 {
        self.look_up(&self.life.value, p)
    }

    /// Whether a service reached this tile when the day began.
    pub(crate) fn is_reached(&self, p: Pos, service: Service) -> bool {
        self.index(p).and_then(|i| self.life.served.get(i)).is_some_and(|s| s & (1 << service as u8) != 0)
    }

    /// How attractive a place is, from 0 to 1. Homes like green, water, public buildings and a view.
    /// Shops like company. Nobody likes smoke, crime or jams, but industry minds only the last.
    pub fn appeal(&self, p: Pos, zone: Use) -> f32 {
        self.appeal_of(&self.life, p, zone)
    }

    fn appeal_of(&self, life: &Life, p: Pos, zone: Use) -> f32 {
        let at = |values: &[f32]| self.look_up(values, p);
        let (smoke, crime, jam) = (at(&life.pollution), at(&life.crime), self.jam_of(life, p));
        let score = match zone {
            Use::Residential => {
                0.55 + self.view(p) + at(&life.pleasant) + at(&life.fame)
                    - 0.6 * smoke
                    - 0.3 * crime
                    - 0.12 * jam
            }
            Use::Commercial => {
                0.4 + at(&life.lively) + at(&life.fame) - 0.15 * smoke - 0.3 * crime - 0.15 * jam
            }
            _ => 0.8 - 0.25 * jam,
        };
        score.clamp(0.05, 1.0)
    }

    fn jam_of(&self, life: &Life, p: Pos) -> f32 {
        let near = footprint(Pos::new(p.x - 1, p.y - 1), (3, 3)).map(|q| self.fullness(life, q));
        (near.fold(0.0, f32::max) - 1.0).clamp(0.0, 1.0)
    }

    fn live(&self) -> Life {
        let (width, count) = (self.width as usize, self.tiles.len());
        let everywhere = || footprint(Pos::new(0, 0), (self.width, self.height)).enumerate();
        let residents: i64 =
            self.buildings().filter(|b| b.purpose == Use::Residential).map(Building::people).sum();
        let (traffic, jammed) = self.drive_everywhere();
        let mut life = Life { traffic, jammed, served: vec![0; count], ..Life::default() };

        for b in self.buildings() {
            let Use::Service(service) = b.purpose else { continue };
            if !self.is_open(b) {
                continue;
            }
            let reach = service.reach().ceil() as i32 + 1;
            let corner = Pos::new(b.origin.x - reach, b.origin.y - reach);
            for p in footprint(corner, (b.size.0 + 2 * reach, b.size.1 + 2 * reach)) {
                if let Some(i) = self.index(p).filter(|_| b.serves(p, service)) {
                    life.served[i] |= 1 << service as u8;
                }
            }
        }

        let (mut smoke, mut people) = (vec![0.0; count], vec![0.0; count]);
        let (mut pleasant, mut lively) = (vec![0.0; count], vec![0.0; count]);
        for (i, tile) in self.tiles.iter().enumerate() {
            match tile.cover {
                // Of the cars, whatever the road is made for.
                Cover::Road(road) => {
                    smoke[i] = EXHAUST * (life.traffic[i] / Road::Street.capacity()).min(2.0);
                    pleasant[i] = road.pleasantness();
                }
                Cover::Trees => (smoke[i], pleasant[i]) = (-FILTER, 0.02),
                Cover::Empty if tile.ground == Ground::Water => pleasant[i] = 0.015,
                Cover::Empty => {}
                Cover::Building(id) => {
                    let Some(b) = self.building(id) else { continue };
                    people[i] = b.people() as f32 / (b.size.0 * b.size.1) as f32;
                    match b.purpose {
                        Use::Industrial => {
                            smoke[i] = SMOKE[b.level.clamp(1, 3) as usize - 1];
                            people[i] = 0.0;
                        }
                        Use::Residential | Use::Commercial => lively[i] = 0.015,
                        Use::Civic => (smoke[i], pleasant[i], lively[i]) = (-FILTER, 0.05, 0.05),
                        _ => (pleasant[i], lively[i]) = (0.05, 0.05),
                    }
                }
            }
        }
        life.fame = self.fame();
        life.pleasant = around(&pleasant, width, 4);
        life.lively = around(&lively, width, 4);
        // Dirty air adds up quickly, then it cannot get much worse.
        life.pollution = spread(&smoke, width).into_iter().map(|s| 1.0 - (-2.2 * s.max(0.0)).exp()).collect();
        let size = ((residents as f32 - CRIME_FROM.0) / (CRIME_FROM.1 - CRIME_FROM.0)).clamp(0.0, 1.0);
        life.crime = spread(&people, width).into_iter().map(|n| (n / CROWDED).min(1.0) * size).collect();
        for (crime, served) in life.crime.iter_mut().zip(&life.served) {
            *crime *= if served & (1 << Service::Police as u8) != 0 { POLICED } else { 1.0 };
        }
        let needed = Service::ALL.into_iter().filter(|s| residents >= s.needed_at());
        let needed = needed.fold(0u8, |bits, s| bits | 1 << s as u8);
        life.value = everywhere()
            .map(|(i, p)| {
                let missing = (needed & !life.served[i]).count_ones() as f32;
                let (home, shop) =
                    (self.appeal_of(&life, p, Use::Residential), self.appeal_of(&life, p, Use::Commercial));
                (0.65 * home + 0.35 * shop - 0.06 * missing).clamp(0.0, 1.0)
            })
            .collect();
        life
    }

    /// The road a building uses: the closest one within two tiles.
    fn door(&self, b: &Building) -> Option<usize> {
        let around = Pos::new(b.origin.x - 2, b.origin.y - 2);
        let away = |p: Pos| {
            let beyond = |v: i32, from: i32, size: i32| (from - v).max(v - from - size + 1).max(0);
            beyond(p.x, b.origin.x, b.size.0) + beyond(p.y, b.origin.y, b.size.1)
        };
        let roads = footprint(around, (b.size.0 + 4, b.size.1 + 4)).filter(|p| self.is_road(*p));
        roads.min_by_key(|p| away(*p)).and_then(|p| self.index(p))
    }

    /// Sends everybody to the nearest shops and the nearest industry, and counts who passes where.
    /// Also tells the share of all driving that goes through jams.
    fn drive_everywhere(&self) -> (Vec<f32>, f32) {
        let mut traffic = vec![0.0f32; self.tiles.len()];
        let mut doors: [Vec<(usize, f32)>; 3] = Default::default();
        for b in self.buildings() {
            let kind = match b.purpose {
                Use::Residential => 0,
                Use::Commercial => 1,
                Use::Industrial => 2,
                _ => continue,
            };
            if let Some(door) = self.door(b) {
                doors[kind].push((door, b.people() as f32));
            }
        }
        let [homes, shops, factories] = &doors;
        let total = |doors: &[(usize, f32)]| doors.iter().map(|d| d.1).sum::<f32>();
        let jobs = total(shops) + total(factories);
        if jobs == 0.0 {
            return (traffic, 0.0);
        }
        // Where each road leads, and how far that is. Tunnels are longer than one tile.
        let mut roads: Vec<Vec<(usize, u32)>> = vec![Vec::new(); self.tiles.len()];
        for (i, p) in footprint(Pos::new(0, 0), (self.width, self.height)).enumerate() {
            if !self.is_road(p) {
                continue;
            }
            let mask = self.road_mask(p);
            for side in (0..4).filter(|side| mask & NEIGHBOURS[*side].0 != 0) {
                let q = self.road_beyond(p, side);
                if let Some(j) = self.index(q) {
                    roads[i].push((j, p.x.abs_diff(q.x) + p.y.abs_diff(q.y)));
                }
            }
        }
        let capacity = |tile: &Tile| match tile.cover {
            Cover::Road(road) => road.capacity(),
            _ => f32::MAX,
        };
        let to_work = |jobs_there: f32| WORKERS * jobs_there / jobs;
        let scaled = |doors: &[(usize, f32)], share: f32| -> Vec<(usize, f32)> {
            doors.iter().map(|(door, people)| (*door, people * share)).collect()
        };
        let mut shoppers = scaled(homes, to_work(total(shops)) + SHOPPERS);
        shoppers.extend(scaled(factories, DELIVERIES));
        let workers = scaled(homes, to_work(total(factories)));
        for wave in 1..=WAVES {
            // What the roads will carry at the end of the day if it goes on like this.
            let full: Vec<f32> = traffic
                .iter()
                .zip(&self.tiles)
                .map(|(t, tile)| t * WAVES as f32 / (wave as f32 - 1.0).max(1.0) / capacity(tile))
                .collect();
            self.flow(&roads, &full, &shoppers, shops, &mut traffic);
            self.flow(&roads, &full, &workers, factories, &mut traffic);
        }

        let all: f32 = traffic.iter().sum();
        let stuck: f32 =
            traffic.iter().zip(&self.tiles).filter(|(t, tile)| **t > capacity(tile)).map(|(t, _)| t).sum();
        (traffic, if all > 0.0 { (stuck / all).max(0.0) } else { 0.0 })
    }

    /// Moves one wave of trips along the quickest roads to the closest of the goals. Where several
    /// roads are equally quick, they share the traffic.
    fn flow(
        &self,
        roads: &[Vec<(usize, u32)>],
        full: &[f32],
        trips: &[(usize, f32)],
        goals: &[(usize, f32)],
        traffic: &mut [f32],
    ) {
        let slow = |i: usize| {
            let Cover::Road(road) = self.tiles[i].cover else { return 100 };
            (road.slowness() * (1.0 + DETOUR * (full[i] * full[i]).min(4.0))) as u32
        };
        let mut far = vec![u32::MAX; roads.len()];
        let mut next = BinaryHeap::new();
        for (goal, _) in goals {
            far[*goal] = 0;
            next.push(Reverse((0, *goal)));
        }
        let mut order = Vec::new();
        while let Some(Reverse((distance, i))) = next.pop() {
            if distance > far[i] {
                continue;
            }
            // The same goal may be in the list more than once.
            if order.last() != Some(&i) {
                order.push(i);
            }
            // Seen from the goal: whoever comes from `j` has to pass `i`.
            for (j, length) in &roads[i] {
                let distance = distance + length * slow(i);
                if distance < far[*j] {
                    far[*j] = distance;
                    next.push(Reverse((distance, *j)));
                }
            }
        }
        let mut passing = vec![0.0f32; roads.len()];
        for (start, people) in trips.iter().filter(|(start, _)| far[*start] != u32::MAX) {
            passing[*start] += people / WAVES as f32;
        }
        for i in order.into_iter().rev() {
            let people = std::mem::take(&mut passing[i]);
            if people == 0.0 {
                continue;
            }
            traffic[i] += people;
            let closer = || {
                let quickest =
                    |(j, length): &&(usize, u32)| far[*j].saturating_add(length * slow(*j)) == far[i];
                roads[i].iter().filter(quickest)
            };
            let ways = closer().count().max(1) as f32;
            for (j, _) in closer() {
                passing[*j] += people / ways;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;

    fn building(x: i32, y: i32, purpose: Use, level: u8) -> Command {
        let (recipe, origin) = ("a".into(), Pos::new(x, y));
        Command::Build(Building { recipe, origin, size: (1, 1), seed: 0, purpose, level, facing: None })
    }

    fn rich(width: i32, height: i32) -> City {
        let mut city = City::flat(width, height);
        city.set_funds(1_000_000);
        city
    }

    #[test]
    fn everybody_drives_to_the_closest_work_and_a_second_road_shares_the_traffic() {
        let mut city = rich(20, 9);
        (1..19).for_each(|x| city.apply(Command::Road(Road::Street, Pos::new(x, 4))).unwrap());
        for x in 1..6 {
            city.apply(building(x, 3, Use::Residential, 3)).unwrap();
        }
        city.apply(building(12, 3, Use::Industrial, 1)).unwrap();
        city.apply(building(18, 3, Use::Industrial, 1)).unwrap();
        city.refresh();
        let load = |city: &City, x, y| (city.traffic(Pos::new(x, y)) * Road::Street.capacity()).round();
        assert_eq!(load(&city, 9, 4), 150.0, "half of 300 people");
        assert_eq!((load(&city, 1, 4), load(&city, 15, 4)), (30.0, 0.0));
        // The same way round by two other roads: 4 is blocked in the middle.
        city.apply(Command::Bulldoze(Pos::new(9, 4))).unwrap();
        for y in [2, 6] {
            (8..11).for_each(|x| city.apply(Command::Road(Road::Street, Pos::new(x, y))).unwrap());
        }
        for (x, y) in [(8, 3), (8, 5), (10, 3), (10, 5)] {
            city.apply(Command::Road(Road::Street, Pos::new(x, y))).unwrap();
        }
        city.refresh();
        assert_eq!((load(&city, 9, 2), load(&city, 9, 6)), (75.0, 75.0));
    }

    #[test]
    fn a_longer_way_round_takes_traffic_off_a_full_road() {
        let mut city = rich(24, 9);
        (1..23).for_each(|x| city.apply(Command::Road(Road::Street, Pos::new(x, 4))).unwrap());
        for x in 1..7 {
            city.apply(building(x, 3, Use::Residential, 3)).unwrap();
            city.apply(building(x, 5, Use::Residential, 3)).unwrap();
            city.apply(building(x, 2, Use::Residential, 3)).unwrap();
        }
        city.apply(building(22, 3, Use::Industrial, 1)).unwrap();
        city.refresh();
        let middle = Pos::new(14, 4);
        let before = city.traffic(middle);
        assert!(before > 1.5 && city.stats().jammed > 0.5, "{before}");
        for (x, y) in (9..20).map(|x| (x, 7)).chain([(9, 5), (9, 6), (19, 5), (19, 6)]) {
            city.apply(Command::Road(Road::Street, Pos::new(x, y))).unwrap();
        }
        city.refresh();
        assert!(city.traffic(middle) < 0.8 * before, "{} was {before}", city.traffic(middle));
        assert!(city.traffic(Pos::new(14, 7)) > 0.2 * before);
    }

    #[test]
    fn smoke_spreads_fades_and_is_held_back_by_trees() {
        let mut city = rich(30, 30);
        for p in footprint(Pos::new(4, 12), (4, 4)) {
            city.apply(building(p.x, p.y, Use::Industrial, 2)).unwrap();
        }
        city.refresh();
        let smoke = |city: &City, x| city.pollution(Pos::new(x, 13));
        assert!(smoke(&city, 6) > 0.5, "{}", smoke(&city, 6));
        assert!(smoke(&city, 6) > smoke(&city, 9) && smoke(&city, 9) > smoke(&city, 11));
        assert_eq!(smoke(&city, 14), 0.0);
        let before = smoke(&city, 9);
        for p in footprint(Pos::new(8, 10), (1, 8)) {
            city.apply(Command::Trees(p)).unwrap();
        }
        city.refresh();
        assert!(smoke(&city, 9) < before);
        assert!(
            city.appeal(Pos::new(9, 13), Use::Residential) < city.appeal(Pos::new(25, 13), Use::Residential)
        );
        assert!(city.land_value(Pos::new(9, 13)) < city.land_value(Pos::new(25, 13)));
    }

    #[test]
    fn crime_needs_a_crowd_and_fears_the_police() {
        let mut city = rich(40, 40);
        for p in footprint(Pos::new(10, 10), (6, 6)) {
            city.apply(building(p.x, p.y, Use::Residential, 3)).unwrap();
        }
        city.refresh();
        let (middle, away) = (Pos::new(12, 12), Pos::new(30, 30));
        let before = city.crime(middle);
        assert!(before > 0.5 && city.crime(away) == 0.0, "{before}");
        city.apply(building(18, 12, Use::Service(Service::Police), 1)).unwrap();
        city.refresh();
        assert!(city.crime(middle) < before / 2.0);
    }

    #[test]
    fn nothing_is_counted_twice_and_lost_when_reach_meets_the_edge() {
        let ones = vec![1.0; 12];
        let sums = around(&ones, 4, 1);
        assert_eq!(sums[..4], [4.0, 6.0, 6.0, 4.0]);
        assert_eq!(sums[4..8], [6.0, 9.0, 9.0, 6.0]);
    }
}
