//! Boats and ships. Like the traffic they are only for show.

use crate::traffic::{WAYS, bridge_at, step};
use omarcity_art::Boat;
use omarcity_sim::{City, Cover, Ground, Pos, Stats, footprint, noise_hash};
use std::collections::{HashMap, HashSet};

const FADE: f32 = 1.2;
/// Water tiles for each small boat, and the most there are.
const WATER_PER_BOAT: usize = 70;
const MOST: usize = 18;
/// Jobs in industry for each cargo ship after the first.
const JOBS_PER_SHIP: i64 = 400;
const MOST_SHIPS: usize = 4;
/// Lowest deck that a boat fits under, in units.
const CLEARANCE: f32 = 14.0;
/// How far the water lies below the land.
const DEPTH: f32 = 5.0;
/// A boat that cannot go on for this long disappears.
const PATIENCE: f32 = 6.0;

/// A boat on its way from the middle of one tile to the middle of the next. Both tiles are its own
/// for that time, so boats never touch.
struct Sailor {
    kind: Boat,
    tile: Pos,
    way: usize,
    /// Units towards the next tile.
    done: f32,
    age: f32,
    waited: f32,
    /// Tiles left before it disappears.
    trip: u32,
    leaving: Option<f32>,
}

pub struct Sight {
    pub kind: Boat,
    pub facing: u8,
    /// In units, 32 per tile.
    pub at: (f32, f32),
    pub up: f32,
    pub alpha: u8,
}

#[derive(Default)]
pub struct Boats {
    sailors: Vec<Sailor>,
    /// Water with nothing on it, and the part of it that is wide enough for ships.
    water: Vec<Pos>,
    deep: Vec<Pos>,
    ships_wanted: usize,
    clock: f32,
    next_count: f32,
    dice: u32,
}

fn is_open(city: &City, p: Pos) -> bool {
    city.tile(p).is_some_and(|t| t.ground == Ground::Water && t.cover == Cover::Empty)
}

/// Whether a boat can be on this tile while going this way.
fn fits(city: &City, kind: Boat, p: Pos, way: usize) -> bool {
    match kind {
        // Longer than half a tile to every side.
        Boat::Cargo(_) => footprint(Pos::new(p.x - 1, p.y - 1), (3, 3)).all(|p| is_open(city, p)),
        // The mast is too high for bridges.
        Boat::Sail(_) => is_open(city, p),
        Boat::Fishing(_) => {
            is_open(city, p)
                || bridge_at(city, p).is_some_and(|b| {
                    b.along_x != way.is_multiple_of(2) && b.height(0.0).min(b.height(1.0)) >= CLEARANCE
                })
        }
    }
}

impl Boats {
    fn roll(&mut self, sides: usize) -> usize {
        self.dice = self.dice.wrapping_add(1);
        noise_hash(self.dice as i32, 23, 9) as usize % sides.max(1)
    }

    pub fn update(&mut self, city: &City, stats: &Stats, seconds: f32) {
        if seconds <= 0.0 {
            return;
        }
        self.clock += seconds;
        if self.clock >= self.next_count {
            self.next_count = self.clock + 1.0;
            let map = || footprint(Pos::new(0, 0), (city.width(), city.height()));
            self.water = map().filter(|p| is_open(city, *p)).collect();
            self.deep = map().filter(|p| fits(city, Boat::Cargo(0), *p, 0)).collect();
            self.ships_wanted = match stats.factory_jobs {
                0 => 0,
                jobs => (1 + (jobs / JOBS_PER_SHIP) as usize).min(MOST_SHIPS).min(self.deep.len() / 40),
            };
            self.launch(city);
        }
        self.sail(city, seconds);
    }

    /// Adds one boat if there are too few.
    fn launch(&mut self, city: &City) {
        let ships = self.sailors.iter().filter(|s| matches!(s.kind, Boat::Cargo(_))).count();
        let color = self.roll(8) as u8;
        let (kind, places) = if ships < self.ships_wanted {
            (Boat::Cargo(color), &self.deep)
        } else if self.sailors.len() - ships < (self.water.len() / WATER_PER_BOAT).min(MOST) {
            let kind = if color < 4 { Boat::Sail(color) } else { Boat::Fishing(color) };
            (kind, &self.water)
        } else {
            return;
        };
        let count = places.len();
        let pick = self.roll(count);
        let tile = if ships < self.ships_wanted { self.deep[pick] } else { self.water[pick] };
        let start = self.roll(4);
        let taken = self.taken();
        let free = |p: Pos| !taken.contains(&(p.x, p.y));
        let way = (0..4).map(|n| (start + n) % 4).find(|way| {
            let next = step(tile, *way);
            fits(city, kind, tile, *way) && fits(city, kind, next, *way) && free(tile) && free(next)
        });
        if let Some(way) = way {
            let trip = 40 + self.roll(80) as u32;
            self.sailors.push(Sailor {
                kind,
                tile,
                way,
                done: 0.0,
                age: 0.0,
                waited: 0.0,
                trip,
                leaving: None,
            });
        }
    }

    fn taken(&self) -> HashSet<(i32, i32)> {
        let both = |s: &Sailor| [s.tile, step(s.tile, s.way)].map(|p| (p.x, p.y));
        self.sailors.iter().flat_map(both).collect()
    }

    fn sail(&mut self, city: &City, seconds: f32) {
        let mut taken = self.taken();
        for i in 0..self.sailors.len() {
            let roll = self.roll(1 << 12);
            let s = &mut self.sailors[i];
            s.age += seconds;
            if let Some(leaving) = &mut s.leaving {
                *leaving += seconds;
            } else if s.trip == 0 || s.waited > PATIENCE {
                s.leaving = Some(0.0);
            }
            let speed = match s.kind {
                Boat::Sail(_) => 7.0,
                Boat::Fishing(_) => 9.0,
                Boat::Cargo(_) => 6.0,
            };
            s.done += speed * seconds;
            if s.done < 32.0 {
                continue;
            }
            // In the middle of the next tile: choose where to go from here.
            let here = step(s.tile, s.way);
            let open = |way: usize| {
                let next = step(here, way);
                fits(city, s.kind, here, way)
                    && fits(city, s.kind, next, way)
                    && !taken.contains(&(next.x, next.y))
            };
            let (right, left, back) = ((s.way + 1) % 4, (s.way + 3) % 4, (s.way + 2) % 4);
            let turns = if roll % 2 == 0 { [right, left] } else { [left, right] };
            // Mostly straight on. Turning around is only for dead ends.
            let order = match roll / 2 % 7 {
                0 => [turns[0], s.way, turns[1]],
                _ => [s.way, turns[0], turns[1]],
            };
            // The tile behind belongs to this boat, so it can always go back there.
            let behind = fits(city, s.kind, here, back) && fits(city, s.kind, s.tile, back);
            let way = order.into_iter().find(|w| open(*w)).or(behind.then_some(back));
            let Some(way) = way else {
                (s.done, s.waited) = (32.0, s.waited + seconds);
                continue;
            };
            taken.remove(&(s.tile.x, s.tile.y));
            let next = step(here, way);
            taken.insert((next.x, next.y));
            (s.tile, s.way, s.waited) = (here, way, 0.0);
            s.done = (s.done - 32.0).min(4.0);
            s.trip = s.trip.saturating_sub(1);
        }
        self.sailors.retain(|s| {
            // Someone may have built a bridge here.
            let afloat = fits(city, s.kind, s.tile, s.way) && fits(city, s.kind, step(s.tile, s.way), s.way);
            afloat && s.leaving.is_none_or(|l| l < FADE)
        });
    }

    /// Everything to draw, by the tile after which it has to be drawn.
    pub fn sights(&self, city: &City) -> HashMap<(i32, i32), Vec<Sight>> {
        let mut sights: HashMap<(i32, i32), Vec<Sight>> = HashMap::new();
        for s in &self.sailors {
            let (dx, dy) = WAYS[s.way];
            let at = (
                s.tile.x as f32 * 32.0 + 16.0 + dx as f32 * s.done,
                s.tile.y as f32 * 32.0 + 16.0 + dy as f32 * s.done,
            );
            // The tile under the part closest to the viewer. Water lies lower than the land, so
            // everything on it shows further down the screen.
            let half = s.kind.length() / 2.0;
            let reach = if s.way.is_multiple_of(2) { (half, 0.0) } else { (0.0, half) };
            let front = Pos::new(
                ((at.0 + reach.0 + DEPTH) / 32.0).floor() as i32,
                ((at.1 + reach.1 + DEPTH) / 32.0).floor() as i32,
            );
            let under = Pos::new((at.0 / 32.0).floor() as i32, (at.1 / 32.0).floor() as i32);
            let is_water = city.tile(front).is_some_and(|t| t.ground == Ground::Water);
            let tile = if is_water { front } else { under };
            let shown = (s.age / FADE).min(1.0) * (1.0 - s.leaving.unwrap_or(0.0) / FADE).clamp(0.0, 1.0);
            sights.entry((tile.x, tile.y)).or_default().push(Sight {
                kind: s.kind,
                facing: s.way as u8,
                at,
                up: -DEPTH,
                alpha: (shown * 255.0) as u8,
            });
        }
        sights
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All water, with a bridge from one side to the other.
    fn lake(bridge: bool) -> City {
        let side = 24;
        let empty = "row ".to_string() + &"~.".repeat(side) + "\n";
        let crossing = "row ".to_string() + &"b.".repeat(side) + "\n";
        let rows: String =
            (0..side).map(|y| if bridge && y == 12 { crossing.as_str() } else { empty.as_str() }).collect();
        City::from_text(&format!("omarcity 1\nsize {side} {side}\n{rows}")).unwrap()
    }

    fn sail(city: &City, check: impl Fn(&Boats)) -> Boats {
        let stats = Stats { factory_jobs: 900, ..Stats::default() };
        let mut boats = Boats::default();
        for _ in 0..6000 {
            boats.update(city, &stats, 0.05);
            check(&boats);
        }
        boats
    }

    #[test]
    fn boats_stay_on_water_and_never_touch() {
        let city = lake(false);
        let boats = sail(&city, |boats| {
            let mut tiles: Vec<(i32, i32)> = boats
                .sailors
                .iter()
                .flat_map(|s| [s.tile, step(s.tile, s.way)])
                .map(|p| (p.x, p.y))
                .collect();
            assert!(tiles.iter().all(|(x, y)| is_open(&city, Pos::new(*x, *y))));
            let count = tiles.len();
            tiles.sort();
            tiles.dedup();
            assert_eq!(tiles.len(), count, "two boats on one tile");
        });
        assert!(boats.sailors.len() >= 5);
        assert!(boats.sailors.iter().any(|s| matches!(s.kind, Boat::Cargo(_))));
    }

    #[test]
    fn only_low_boats_pass_below_a_bridge() {
        let city = lake(true);
        let passed = std::cell::Cell::new(0);
        sail(&city, |boats| {
            for s in boats.sailors.iter().filter(|s| s.tile.y == 12) {
                assert!(matches!(s.kind, Boat::Fishing(_)) && !s.way.is_multiple_of(2));
                passed.set(passed.get() + 1);
            }
        });
        assert!(passed.get() > 0, "nobody went below the bridge");
    }

    #[test]
    fn there_are_no_boats_without_water_and_no_ships_without_industry() {
        let mut boats = Boats::default();
        (0..200).for_each(|_| boats.update(&City::flat(20, 20), &Stats::default(), 0.1));
        assert!(boats.sailors.is_empty());
        (0..900).for_each(|_| boats.update(&lake(false), &Stats::default(), 0.1));
        assert!(!boats.sailors.is_empty());
        assert!(boats.sailors.iter().all(|s| !matches!(s.kind, Boat::Cargo(_))));
    }
}
