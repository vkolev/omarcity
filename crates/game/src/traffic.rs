//! Cars, trucks and buses. They show how busy each road is. What the traffic does to the city is
//! worked out in the simulation, from everybody's way to work.

use omarcity_art::{BridgeTile, RoadKind, RoadTile, Slope, Vehicle};
use omarcity_sim::{
    City, Cover, EAST, Ground, NEIGHBOURS, NORTH, Pos, Road, SOUTH, Service, Stats, Use, WEST, noise_hash,
};
use std::collections::HashMap;

/// Steps for +x, +y, -x, -y. Turning right is one further in this list.
pub const WAYS: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
/// Units per second.
const SPEED: f32 = 22.0;
/// How much faster they go on highways.
const FAST: f32 = 1.6;
/// Distance of the lanes from the middle of the road. Streets have only the first.
const LANES: [f32; 2] = [5.0, 10.5];
const GAP: f32 = 3.0;
const MOST: usize = 500;
/// Seconds each direction has a green light.
const GREEN: f32 = 4.0;
/// After waiting this long a driver squeezes past, so a jam can never last forever.
const PATIENCE: f32 = 9.0;
const FADE: f32 = 0.6;

struct Driver {
    kind: Vehicle,
    tile: Pos,
    /// Directions, as an index into `WAYS`.
    enters: usize,
    leaves: usize,
    /// Lanes in which it comes onto this tile and leaves it, as an index into `LANES`.
    lane: usize,
    exit: usize,
    /// Units driven on this tile. Negative inside a tunnel, on the way to it.
    driven: f32,
    waited: f32,
    age: f32,
    /// Tiles left before the driver parks.
    trip: u32,
    /// Seconds since parking.
    parked: Option<f32>,
}

/// What the others need to know about a driver to keep their distance.
struct Spot {
    index: usize,
    driven: f32,
    half: f32,
    lane: usize,
    exit: usize,
}

/// One vehicle, ready to be drawn.
pub struct Sight {
    pub kind: Vehicle,
    pub facing: u8,
    /// In units, 32 per tile.
    pub at: (f32, f32),
    pub up: f32,
    pub alpha: u8,
}

#[derive(Default)]
pub struct Traffic {
    drivers: Vec<Driver>,
    /// Roads with something built beside them, where trips start and end.
    doors: Vec<Pos>,
    /// Roads that lead to a neighbour, and the direction in which its people arrive.
    entries: Vec<(Pos, usize)>,
    /// Fire engines, police cars and ambulances, one entry per station.
    emergency: Vec<Vehicle>,
    wanted: usize,
    clock: f32,
    next_count: f32,
    dice: u32,
}

pub fn step(p: Pos, way: usize) -> Pos {
    Pos::new(p.x + WAYS[way].0, p.y + WAYS[way].1)
}

/// The points a vehicle passes on one tile, relative to its corner. It keeps to the right.
fn path(enters: usize, leaves: usize, lane: usize, exit: usize) -> Vec<(f32, f32)> {
    let toward = |way: usize, d: f32| (WAYS[way].0 as f32 * d, WAYS[way].1 as f32 * d);
    let at = |parts: &[(f32, f32)]| {
        parts.iter().fold((16.0, 16.0), |sum: (f32, f32), p| (sum.0 + p.0, sum.1 + p.1))
    };
    let (lane_in, lane_out) = (toward((enters + 1) % 4, LANES[lane]), toward((leaves + 1) % 4, LANES[exit]));
    let start = at(&[toward(enters, -16.0), lane_in]);
    let end = at(&[toward(leaves, 16.0), lane_out]);
    if enters == leaves && lane != exit {
        // Changes lanes on the half where the road is wide for sure.
        vec![start, at(&[if exit < lane { lane_out } else { lane_in }]), end]
    } else if enters == leaves {
        vec![start, end]
    } else if (enters + 2) % 4 == leaves {
        // Turning around at the end of a road.
        vec![start, at(&[lane_in]), at(&[lane_out]), end]
    } else {
        vec![start, at(&[lane_in, lane_out]), end]
    }
}

fn length(path: &[(f32, f32)]) -> f32 {
    path.windows(2).map(|w| (w[1].0 - w[0].0).abs() + (w[1].1 - w[0].1).abs()).sum()
}

/// Position and direction after driving some distance. All pieces run along x or y,
/// or nearly so while changing lanes.
fn along(path: &[(f32, f32)], mut distance: f32) -> ((f32, f32), usize) {
    let mut last = (path[0], 0);
    for w in path.windows(2) {
        let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
        let piece = dx.abs() + dy.abs();
        if piece < 0.01 {
            continue;
        }
        let way = match dx.abs() > dy.abs() {
            true if dx > 0.0 => 0,
            false if dy > 0.0 => 1,
            true => 2,
            false => 3,
        };
        let t = (distance / piece).min(1.0);
        last = ((w[0].0 + dx * t, w[0].1 + dy * t), way);
        if distance <= piece {
            break;
        }
        distance -= piece;
    }
    last
}

/// Where a road leads this way, and how many tiles of hill are in between.
fn beyond(city: &City, p: Pos, way: usize) -> (Pos, i32) {
    let next = city.road_beyond(p, (way + 1) % 4);
    (next, (next.x - p.x).abs() + (next.y - p.y).abs() - 1)
}

/// Lanes in each direction where a vehicle leaves `p` this way. The narrower road decides.
fn lanes_out(city: &City, p: Pos, way: usize) -> usize {
    let next = beyond(city, p, way).0;
    // The mouth of a tunnel has room for one.
    let is_narrow = |p: Pos| city.road(p) == Some(Road::Street) || city.tunnel_at(p).is_some();
    if is_narrow(p) || is_narrow(next) { 1 } else { LANES.len() }
}

/// How many people drive here. A wide road that is half empty can still have more than a jammed street.
pub fn volume(city: &City, p: Pos) -> f32 {
    city.road(p).map_or(0.0, |road| city.traffic(p) * road.capacity() / Road::Street.capacity())
}

/// Whether the road at `p` goes on this way.
fn joins(city: &City, p: Pos, way: usize) -> bool {
    city.road_mask(p) & [EAST, SOUTH, WEST, NORTH][way] != 0
}

/// Whether driving this way from `p` leads to a neighbour.
fn leaves_town(city: &City, p: Pos, way: usize) -> bool {
    city.highways(p) & [EAST, SOUTH, WEST, NORTH][way] != 0
}

pub fn road_kind(road: Road) -> RoadKind {
    match road {
        Road::Street => RoadKind::Street,
        Road::Avenue => RoadKind::Avenue,
        Road::Highway => RoadKind::Highway,
    }
}

/// What the road here looks like, with the roads it joins.
pub fn road_tile(city: &City, p: Pos) -> Option<RoadTile> {
    let kind = road_kind(city.road(p)?);
    // Roads that lead off the map go on as they are.
    let mut tile = RoadTile::new(kind, city.road_mask(p) | city.highways(p));
    for (side, arm) in tile.arms.iter_mut().enumerate() {
        let beyond = Pos::new(p.x + NEIGHBOURS[side].1, p.y + NEIGHBOURS[side].2);
        if let (Some(arm), Some(road)) = (arm, city.road(beyond)) {
            *arm = road_kind(road);
        }
    }
    Some(tile)
}

/// What kind of bridge a road over water belongs to. `None` on land.
pub fn bridge_at(city: &City, p: Pos) -> Option<BridgeTile> {
    let is_bridge =
        |p: Pos| city.tile(p).is_some_and(|t| t.ground == Ground::Water && matches!(t.cover, Cover::Road(_)));
    if !is_bridge(p) {
        return None;
    }
    let road = road_tile(city, p)?;
    let mask = city.road_mask(p);
    // Only a tile with both ends connected and no side roads can be part of a raised bridge.
    let axis = |mask: u8| match mask {
        m if m == EAST | WEST => Some(true),
        m if m == NORTH | SOUTH => Some(false),
        _ => None,
    };
    let Some(along_x) = axis(mask) else {
        return Some(BridgeTile { road, along_x: true, index: 0, length: 1 });
    };
    let ways = if along_x { [2, 0] } else { [3, 1] };
    let [before, after] = ways.map(|way| {
        let mut next = step(p, way);
        let mut count = 0;
        while is_bridge(next) && axis(city.road_mask(next)) == Some(along_x) {
            count += 1;
            next = step(next, way);
        }
        count
    });
    Some(BridgeTile { road, along_x, index: before, length: before + 1 + after })
}

impl Traffic {
    fn roll(&mut self, sides: usize) -> usize {
        self.dice = self.dice.wrapping_add(1);
        noise_hash(self.dice as i32, 17, 5) as usize % sides.max(1)
    }

    pub fn update(&mut self, city: &City, stats: &Stats, seconds: f32) {
        if seconds <= 0.0 {
            return;
        }
        self.clock += seconds;
        if self.clock >= self.next_count {
            self.next_count = self.clock + 1.0;
            self.count(city, stats);
        }
        // One at a time, so that a new town fills its streets gradually.
        if self.drivers.len() < self.wanted && !self.doors.is_empty() {
            self.set_off(city, stats);
        }
        self.drive(city, seconds);
    }

    fn count(&mut self, city: &City, stats: &Stats) {
        let mut roads = 0;
        self.doors.clear();
        self.entries.clear();
        let on_call = |purpose| match purpose {
            Use::Service(Service::Fire) => Some(Vehicle::FireEngine),
            Use::Service(Service::Police) => Some(Vehicle::Police),
            Use::Service(Service::Hospital) => Some(Vehicle::Ambulance),
            _ => None,
        };
        self.emergency = city.buildings().filter_map(|b| on_call(b.purpose)).collect();
        for y in 0..city.height() {
            for x in 0..city.width() {
                let p = Pos::new(x, y);
                if !city.is_road(p) {
                    continue;
                }
                roads += if city.road(p) == Some(Road::Street) { 1 } else { LANES.len() };
                let out = (0..4).filter(|way| leaves_town(city, p, *way));
                self.entries.extend(out.map(|way| (p, (way + 2) % 4)));
                let built =
                    |way| matches!(city.tile(step(p, way)).map(|t| t.cover), Some(Cover::Building(_)));
                if city.road_mask(p) != 0 && (0..4).any(built) {
                    self.doors.push(p);
                }
            }
        }
        let busy = (stats.residents / 8 + (stats.shop_jobs + stats.factory_jobs) / 10) as usize;
        self.wanted = busy.min(roads * 2 / 5).min(MOST);
    }

    fn set_off(&mut self, city: &City, stats: &Stats) {
        let visitor = !self.entries.is_empty() && self.roll(4) == 0;
        let (tile, way) = if visitor {
            let pick = self.roll(self.entries.len());
            self.entries[pick]
        } else {
            // More of them set off where the roads are busy.
            let picks = [self.roll(self.doors.len()), self.roll(self.doors.len())];
            let busier = volume(city, self.doors[picks[0]]) >= volume(city, self.doors[picks[1]]);
            let pick = picks[!busier as usize];
            let start = self.roll(4);
            let tile = self.doors[pick];
            // Appear while leaving a tile, facing a road that exists.
            let ways = (0..4).map(|i| (start + i) % 4);
            let Some(way) = ways.into_iter().find(|w| joins(city, tile, *w)) else { return };
            (tile, way)
        };
        if !city.is_road(tile) {
            return;
        }
        let lane = self.roll(lanes_out(city, tile, way));
        let crowded = self.drivers.iter().any(|d| d.tile == tile && d.enters == way && d.lane == lane);
        if crowded {
            return;
        }
        let color = self.roll(8) as u8;
        let jobs = (stats.shop_jobs + stats.factory_jobs).max(1);
        let industry = (stats.factory_jobs * 20 / jobs) as usize;
        let kind = match self.roll(100) {
            n if n < 9 && stats.residents >= 150 => Vehicle::Bus,
            n if (10..10 + industry).contains(&n) => Vehicle::Truck(color),
            n if n >= 85 => Vehicle::Van(color),
            _ => Vehicle::Car(color),
        };
        // Up to two on the road for every station.
        let turn = self.roll(self.emergency.len());
        let on_duty = |kind| self.drivers.iter().filter(|d| d.kind == kind).count();
        let kind = match self.emergency.get(turn) {
            Some(&car) if on_duty(car) < 2 * self.emergency.iter().filter(|e| **e == car).count() => car,
            _ => kind,
        };
        let trip = 15 + self.roll(50) as u32;
        let leaves = way;
        self.drivers.push(Driver {
            kind,
            tile,
            enters: way,
            leaves,
            lane,
            exit: lane,
            driven: if visitor { 0.0 } else { 10.0 },
            waited: 0.0,
            age: 0.0,
            trip,
            parked: None,
        });
    }

    /// Whether a crossing lets traffic in from this direction.
    fn is_green(&self, city: &City, tile: Pos, enters: usize) -> bool {
        if city.road_mask(tile).count_ones() < 3 {
            return true;
        }
        let offset = noise_hash(tile.x, tile.y, 3) % 8;
        let phase = (self.clock + offset as f32) % (2.0 * GREEN);
        let along_x = phase < GREEN;
        // A short pause between the two, so the crossing clears.
        let clearing = phase % GREEN > GREEN - 0.8;
        !clearing && along_x == enters.is_multiple_of(2)
    }

    fn drive(&mut self, city: &City, seconds: f32) {
        // Everyone on a tile who came in from the same side.
        let mut lanes: HashMap<_, Vec<Spot>> = HashMap::new();
        for (i, d) in self.drivers.iter().enumerate() {
            let half = d.kind.length() / 2.0;
            lanes.entry((d.tile.x, d.tile.y, d.enters)).or_default().push(Spot {
                index: i,
                driven: d.driven,
                half,
                lane: d.lane,
                exit: d.exit,
            });
        }
        let doors: std::collections::HashSet<(i32, i32)> = self.doors.iter().map(|p| (p.x, p.y)).collect();
        for i in 0..self.drivers.len() {
            let d = &self.drivers[i];
            let whole = length(&path(d.enters, d.leaves, d.lane, d.exit));
            let (next, hidden) = beyond(city, d.tile, d.leaves);
            let hidden = hidden as f32 * 32.0;
            let half = d.kind.length() / 2.0;
            // Free road ahead, measured between bumpers.
            let mut free = f32::MAX;
            let lane = |p: Pos, way: usize| lanes.get(&(p.x, p.y, way)).into_iter().flatten();
            for other in lane(d.tile, d.enters) {
                let ahead = other.driven > d.driven || (other.driven == d.driven && other.index < i);
                // Side by side is fine only while both stay in their lanes.
                let apart = other.lane == other.exit && d.lane == d.exit && other.lane != d.lane;
                if other.index != i && ahead && !apart {
                    free = free.min(other.driven - d.driven - other.half - half);
                }
            }
            for other in lane(next, d.leaves) {
                if other.index != i && other.lane == d.exit {
                    free = free.min(other.driven + hidden + whole - d.driven - other.half - half);
                }
            }
            let to_line = whole - d.driven - half;
            if (0.0..8.0).contains(&to_line) && !self.is_green(city, next, d.leaves) {
                free = free.min(to_line + GAP);
            }
            let pace = if matches!(d.kind, Vehicle::Bus | Vehicle::Truck(_)) { 0.8 } else { 1.0 };
            let pace = if city.road(d.tile) == Some(Road::Highway) { pace * FAST } else { pace };
            let crowd = 1.0 + (city.traffic(d.tile) - 1.0).clamp(0.0, 1.0);
            let step_length = SPEED * pace / crowd * seconds;
            let impatient = d.waited > PATIENCE;
            let moves = if impatient { step_length } else { step_length.min((free - GAP).max(0.0)) };

            let options: Vec<usize> =
                (0..4).filter(|way| joins(city, next, *way) || leaves_town(city, next, *way)).collect();
            let roll = self.roll(1 << 16);
            let d = &mut self.drivers[i];
            d.age += seconds;
            d.waited = match moves > step_length * 0.2 {
                true if impatient => d.waited - seconds * 4.0,
                true => 0.0,
                false => d.waited + seconds,
            };
            if d.waited > PATIENCE + 0.1 {
                d.waited = PATIENCE + 6.0;
            }
            if let Some(parked) = &mut d.parked {
                *parked += seconds;
            } else if d.driven > whole - SPEED * FADE && leaves_town(city, d.tile, d.leaves) {
                // Fades away on the last stretch, on the way to the neighbour.
                d.parked = Some(0.0);
            } else if d.trip == 0 && doors.contains(&(d.tile.x, d.tile.y)) {
                d.parked = Some(0.0);
            }
            d.driven += moves;
            if d.driven >= whole {
                if !city.is_road(next) {
                    // The road ahead is gone.
                    d.parked = Some(FADE);
                    d.driven = whole;
                    continue;
                }
                d.driven -= whole + hidden;
                let came_from = d.tile;
                d.tile = next;
                d.enters = d.leaves;
                d.trip = d.trip.saturating_sub(1);
                let back = (d.enters + 2) % 4;
                let onward: Vec<usize> = options.into_iter().filter(|way| *way != back).collect();
                d.leaves = match onward.len() {
                    0 => back,
                    _ => {
                        // Most go where most people go, and rather straight on than around a corner.
                        let weight = |way: usize| {
                            let busy = 0.1 + volume(city, beyond(city, next, way).0);
                            if way == d.enters { 2.0 * busy } else { busy }
                        };
                        let total: f32 = onward.iter().map(|way| weight(*way)).sum();
                        let mut left = roll as f32 / 65536.0 * total;
                        let picked = onward.iter().find(|way| {
                            left -= weight(**way);
                            left < 0.0
                        });
                        *picked.unwrap_or(&onward[0])
                    }
                };
                let was_narrow = lanes_out(city, came_from, d.enters) == 1;
                let is_crossing = city.road_mask(next).count_ones() > 2;
                d.lane = d.exit;
                d.exit = match lanes_out(city, next, d.leaves) {
                    1 => 0,
                    // Spreads out where the road gets wider. After that, changes lanes now and then, but not
                    // in a curve or on a crossing.
                    _ if was_narrow => roll % LANES.len(),
                    _ if d.enters == d.leaves && !is_crossing && roll % 12 == 0 => 1 - d.lane,
                    _ => d.lane,
                };
            }
        }
        self.drivers.retain(|d| city.is_road(d.tile) && d.parked.is_none_or(|p| p < FADE));
    }

    /// Everything to draw, by the tile after which it has to be drawn.
    pub fn sights(&self, city: &City) -> HashMap<(i32, i32), Vec<Sight>> {
        let mut sights: HashMap<(i32, i32), Vec<Sight>> = HashMap::new();
        for d in self.drivers.iter().filter(|d| d.driven >= 0.0) {
            let ((x, y), way) = along(&path(d.enters, d.leaves, d.lane, d.exit), d.driven);
            let at = (d.tile.x as f32 * 32.0 + x, d.tile.y as f32 * 32.0 + y);
            let ground = city.surface(d.tile).map_or(0.0, |s| Slope(s).height(x, y));
            let up =
                bridge_at(city, d.tile).map_or(ground, |b| b.height(if b.along_x { x } else { y } / 32.0));
            // The tile under the part closest to the viewer, or the ground there would cover it.
            let half = d.kind.length() / 2.0;
            let reach = if way.is_multiple_of(2) { (half, 2.6) } else { (2.6, half) };
            let mut tile =
                (((at.0 + reach.0) / 32.0).floor() as i32, ((at.1 + reach.1) / 32.0).floor() as i32);
            let inward = city.inward(d.tile);
            // The hill in front of an entrance covers what is inside, so it has to come later.
            if matches!(inward, Some(1 | 2)) || !city.is_road(Pos::new(tile.0, tile.1)) {
                tile = (d.tile.x, d.tile.y);
            }
            let shown = (d.age / FADE).min(1.0) * (1.0 - d.parked.unwrap_or(0.0) / FADE).clamp(0.0, 1.0);
            // Into the dark, where the entrance can be seen.
            let light = match inward {
                Some(0) => (y / (half + 3.0)).min(1.0),
                Some(3) => (x / (half + 3.0)).min(1.0),
                _ => 1.0,
            };
            let alpha = (shown * light * 255.0) as u8;
            sights.entry(tile).or_default().push(Sight { kind: d.kind, facing: way as u8, at, up, alpha });
        }
        for tile in sights.values_mut() {
            tile.sort_by(|a, b| (a.at.0 + a.at.1).total_cmp(&(b.at.0 + b.at.1)));
        }
        sights
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use omarcity_sim::{Building, Command, Use};

    /// Crossing roads with dead ends, and houses. One of the roads is always a street, so lanes begin and end.
    fn town(road: Road) -> (City, Stats) {
        let mut city = City::flat(24, 24);
        city.set_funds(1_000_000);
        for i in 2..22 {
            for street in [6, 12, 18] {
                let _ = city.apply(Command::Road(road, Pos::new(i, street)));
                let across = if street == 12 { Road::Street } else { road };
                let _ = city.apply(Command::Road(across, Pos::new(street, i)));
            }
        }
        for x in [3, 8, 14, 20] {
            for y in [5, 11, 17] {
                let (recipe, origin, size) = ("a".into(), Pos::new(x, y), (1, 1));
                let purpose = Use::Residential;
                city.apply(Command::Build(Building {
                    recipe,
                    origin,
                    size,
                    seed: 0,
                    purpose,
                    level: 1,
                    facing: None,
                }))
                .unwrap();
            }
        }
        (city, Stats { residents: 2000, shop_jobs: 300, factory_jobs: 300, ..Stats::default() })
    }

    #[test]
    fn paths_join_from_tile_to_tile() {
        for enters in 0..4 {
            for (leaves, (dx, dy)) in WAYS.into_iter().enumerate() {
                for (lane, exit) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                    let end = *path(enters, leaves, lane, exit).last().unwrap();
                    let next = path(leaves, leaves, exit, 0)[0];
                    let shifted = (next.0 + dx as f32 * 32.0, next.1 + dy as f32 * 32.0);
                    assert_eq!(end, shifted, "{enters} to {leaves}");
                }
            }
        }
    }

    #[test]
    fn traffic_stays_on_roads_keeps_moving_and_rarely_overlaps() {
        for road in Road::ALL {
            let (city, stats) = town(road);
            let outside = watch(&city, &stats);
            assert_eq!(outside > 0, road != Road::Street, "{outside} in the outer lane");
        }
    }

    /// Lets traffic run for two minutes. Returns how often somebody used the outer lane.
    fn watch(city: &City, stats: &Stats) -> usize {
        let mut traffic = Traffic::default();
        let (mut close, mut seen, mut stuck, mut outside) = (0, 0, 0, 0);
        for tick in 0..60 * 120 {
            traffic.update(city, stats, 1.0 / 60.0);
            assert!(traffic.drivers.iter().all(|d| city.is_road(d.tile)));
            if tick % 60 != 0 || tick < 1200 {
                continue;
            }
            let all: Vec<Sight> = traffic.sights(city).into_values().flatten().collect();
            seen += all.len();
            outside += traffic.drivers.iter().filter(|d| d.lane == 1).count();
            stuck += traffic.drivers.iter().filter(|d| d.waited > PATIENCE).count();
            for (i, a) in all.iter().enumerate() {
                let hit = |b: &Sight| (a.at.0 - b.at.0).abs() < 3.0 && (a.at.1 - b.at.1).abs() < 3.0;
                close += all[i + 1..].iter().filter(|b| hit(b)).count();
            }
        }
        println!("seen {seen} close {close} stuck {stuck} drivers {}", traffic.drivers.len());
        assert!(traffic.drivers.len() > 20);
        assert!(close * 40 < seen, "{close} of {seen} overlap");
        assert!(stuck * 20 < seen, "{stuck} of {seen} are stuck");
        outside
    }

    #[test]
    fn nobody_drives_in_an_empty_city_or_on_removed_roads() {
        let mut traffic = Traffic::default();
        traffic.update(&City::flat(5, 5), &Stats::default(), 1.0);
        assert!(traffic.drivers.is_empty());

        let (mut city, stats) = town(Road::Street);
        (0..600).for_each(|_| traffic.update(&city, &stats, 0.05));
        assert!(!traffic.drivers.is_empty());
        for x in 0..24 {
            for y in 0..24 {
                if city.is_road(Pos::new(x, y)) {
                    city.apply(Command::Bulldoze(Pos::new(x, y))).unwrap();
                }
            }
        }
        traffic.update(&city, &stats, 0.05);
        assert!(traffic.drivers.is_empty());
    }

    #[test]
    fn traffic_drives_over_hills_without_jumping() {
        let mut city = City::flat(24, 24);
        for _ in 0..3 {
            city.apply(Command::Shape(Pos::new(9, 9), (5, 5), true)).unwrap();
        }
        let house = |x, y| {
            let (recipe, origin, size) = ("a".into(), Pos::new(x, y), (1, 1));
            Command::Build(Building {
                recipe,
                origin,
                size,
                seed: 0,
                purpose: Use::Residential,
                level: 1,
                facing: None,
            })
        };
        (2..22).for_each(|x| city.apply(Command::Road(Road::Street, Pos::new(x, 11))).unwrap());
        [3, 11, 20].into_iter().for_each(|x| city.apply(house(x, 10)).unwrap());
        let stats = Stats { residents: 2000, ..Stats::default() };
        let mut traffic = Traffic::default();
        let mut highest = 0.0f32;
        for _ in 0..4000 {
            traffic.update(&city, &stats, 0.05);
            for sight in traffic.sights(&city).into_values().flatten() {
                highest = highest.max(sight.up);
                assert!((0.0..=24.0).contains(&sight.up));
            }
        }
        assert_eq!(highest, 24.0, "somebody reached the top");
    }

    #[test]
    fn traffic_goes_through_tunnels_unseen() {
        let mut city = City::flat(24, 24);
        for _ in 0..2 {
            city.apply(Command::Shape(Pos::new(9, 9), (5, 5), true)).unwrap();
        }
        let from = Pos::new(7, 11);
        city.apply(Command::Tunnel(from)).unwrap();
        let to = city.tunnel_at(from).unwrap().to;
        (1..7)
            .chain(to.x + 1..23)
            .for_each(|x| city.apply(Command::Road(Road::Street, Pos::new(x, 11))).unwrap());
        for x in [2, 21] {
            let (recipe, origin, size) = ("a".into(), Pos::new(x, 10), (1, 1));
            let purpose = Use::Residential;
            city.apply(Command::Build(Building {
                recipe,
                origin,
                size,
                seed: 0,
                purpose,
                level: 1,
                facing: None,
            }))
            .unwrap();
        }
        let stats = Stats { residents: 2000, ..Stats::default() };
        let mut traffic = Traffic::default();
        let (mut inside, mut out) = (0, 0);
        for _ in 0..6000 {
            traffic.update(&city, &stats, 0.05);
            inside += traffic.drivers.iter().filter(|d| d.driven < 0.0).count();
            out += traffic.drivers.iter().filter(|d| d.tile == to && d.enters == 0 && d.driven > 0.0).count();
            for sight in traffic.sights(&city).into_values().flatten() {
                let x = sight.at.0 / 32.0;
                assert!(x <= from.x as f32 + 1.0 || x >= to.x as f32, "seen inside the hill at {x}");
            }
        }
        assert!(inside > 0 && out > 0, "{inside} inside, {out} came out");
    }

    #[test]
    fn traffic_comes_from_and_goes_to_a_connected_neighbour() {
        let (mut city, stats) = town(Road::Street);
        for x in [0, 1, 22, 23] {
            city.apply(Command::Road(Road::Street, Pos::new(x, 12))).unwrap();
        }
        let edge = Pos::new(23, 12);
        let visits = |city: &City| {
            let mut traffic = Traffic::default();
            let (mut arriving, mut leaving) = (0, 0);
            for _ in 0..3000 {
                traffic.update(city, &stats, 0.05);
                arriving += traffic.drivers.iter().filter(|d| d.tile == edge && d.enters == 2).count();
                leaving += traffic.drivers.iter().filter(|d| d.tile == edge && d.leaves == 0).count();
            }
            (arriving, leaving)
        };
        assert_eq!(visits(&city), (0, 0));
        let neighbour = city.clone();
        city.meet(1, Some(&neighbour));
        let (arriving, leaving) = visits(&city);
        assert!(arriving > 0 && leaving > 0, "{arriving} {leaving}");
    }

    #[test]
    fn bridges_know_their_length() {
        // Damaged or not, a map full of water is easiest to write as a save.
        let row = "row ~.b.b.b.b.r.\n";
        let empty = "row ~.~.~.~.~.~.\n";
        let text = format!("omarcity 1\nsize 6 3\n{empty}{row}{empty}");
        let city = City::from_text(&text).unwrap();
        let at = |x| bridge_at(&city, Pos::new(x, 1));
        assert_eq!(at(5), None);
        assert_eq!(at(1).unwrap().length, 1, "the open end stays flat");
        assert_eq!(
            at(2).unwrap(),
            BridgeTile {
                road: RoadTile::new(RoadKind::Street, EAST | WEST),
                along_x: true,
                index: 0,
                length: 3
            }
        );
        assert_eq!(at(4).unwrap().index, 2);
    }
}
