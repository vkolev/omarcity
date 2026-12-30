//! The city itself. No graphics, no files, no clock: commands go in, state comes out.

mod bank;
mod disaster;
mod fire;
mod growth;
mod land;
mod landmark;
mod life;
mod neighbour;
mod road;
mod save;
mod service;
mod tunnel;

pub use bank::{INTEREST, LOAN_MONTHS, LOAN_STEP, Loan, SMALLEST_LIMIT};
pub use land::{HIGHEST, Move};
pub use landmark::{FAME_REACH, Landmark, OBSERVATORY_HEIGHT, Wish};
pub use neighbour::{MOST_REGIONS, Neighbour, REGION, opposite, town_name};
pub use road::Road;
pub use service::Service;
pub use tunnel::{LONGEST_TUNNEL, Tunnel};

pub use disaster::{Disaster, DisasterKind, QUIET_DAYS, Repair, Ruin, WARNING};
pub use fire::Fire;
pub use growth::{APPEAL_FOR, Change, Design, LEVEL_AT, Month, PEOPLE_PER_OFFICE, Stats};

/// Money a new city starts with.
pub const STARTING_FUNDS: i64 = 20_000;
pub const HIGHEST_TAX: u8 = 20;

/// Position of a tile. `x` runs down-right on screen, `y` runs down-left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Pos {
    pub x: i32,
    pub y: i32,
}

impl Pos {
    pub fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// Neighbour bits used for road connections, in the order of [`NEIGHBOURS`].
pub const NORTH: u8 = 1; // y - 1
pub const EAST: u8 = 2; // x + 1
pub const SOUTH: u8 = 4; // y + 1
pub const WEST: u8 = 8; // x - 1
pub const NEIGHBOURS: [(u8, i32, i32); 4] = [(NORTH, 0, -1), (EAST, 1, 0), (SOUTH, 0, 1), (WEST, -1, 0)];

/// Which way the front of a building looks, in the order of [`NEIGHBOURS`]. Seen on screen, north lies
/// to the upper right and the turns go clockwise. Only fronts facing south and east show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Facing {
    North,
    East,
    South,
    West,
}

impl Facing {
    pub const ALL: [Facing; 4] = [Facing::North, Facing::East, Facing::South, Facing::West];

    /// A quarter turn clockwise for each step, counter-clockwise when negative.
    pub fn turned(self, quarters: i32) -> Facing {
        Self::ALL[(self as i32 + quarters).rem_euclid(4) as usize]
    }

    /// One step this way on the map.
    pub fn step(self) -> (i32, i32) {
        let (_, dx, dy) = NEIGHBOURS[self as usize];
        (dx, dy)
    }

    /// Whether a lot must turn on its side to look this way when it was drawn looking at `front`.
    pub fn is_across(self, front: Facing) -> bool {
        (self as i32 - front as i32).rem_euclid(2) == 1
    }

    /// The size of a lot of `size` drawn looking at `front`, once it looks this way.
    pub fn lot(self, front: Facing, size: (i32, i32)) -> (i32, i32) {
        if self.is_across(front) { (size.1, size.0) } else { size }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    Grass,
    Water,
}

/// What stands on a tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cover {
    Empty,
    Trees,
    Road(Road),
    /// Index into [`City::buildings`].
    Building(u32),
}

/// What land or a building is for. Land is never zoned civic: those buildings are placed by hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Use {
    Residential,
    Commercial,
    Industrial,
    Civic,
    /// Like civic, but with a job to do.
    Service(Service),
    /// Makes people accept higher taxes.
    Government,
    /// Brings visitors, who spend their money in the shops.
    Culture,
    /// Loved by everybody, and only one of each.
    Landmark(Landmark),
}

impl Use {
    /// Placed by hand, never zoned.
    pub fn is_public(self) -> bool {
        !matches!(self, Use::Residential | Use::Commercial | Use::Industrial)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile {
    pub ground: Ground,
    pub cover: Cover,
    pub zone: Option<Use>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Building {
    /// Recipe name. A string, so saves survive recipes being added or removed.
    pub recipe: String,
    /// The tile with the smallest x and y.
    pub origin: Pos,
    pub size: (i32, i32),
    /// Chooses the variation of the recipe.
    pub seed: u32,
    pub purpose: Use,
    /// How dense it is, from 1 to 3.
    pub level: u8,
    /// Where its front looks. None in saves from before buildings could turn: it stands as drawn.
    pub facing: Option<Facing>,
}

#[derive(Clone, Debug)]
pub enum Command {
    /// Builds a road, or widens a smaller one.
    Road(Road, Pos),
    Trees(Pos),
    Bulldoze(Pos),
    Zone(Pos, Use),
    Build(Building),
    /// Raises an area by one step, or lowers it.
    Shape(Pos, (i32, i32), bool),
    /// Digs straight through the hill from this slope.
    Tunnel(Pos),
    /// Takes a loan from the bank, or raises the one there is.
    Borrow(i64),
    /// Pays back part of the loan early.
    Repay(i64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    OutsideMap,
    Occupied,
    Water,
    NothingThere,
    TooExpensive,
    /// Too steep even for a foundation.
    Sloped,
    /// Land beside water stays where it is.
    Shore,
    /// A road, building or tunnel needs the land as it is.
    Held,
    /// The land cannot get any higher, or lower.
    Limit,
    /// A tunnel begins at a slope that climbs straight ahead.
    NoSlope,
    /// There is no slope on the other side that ends at the same height.
    NoWayOut,
    TooLong,
    /// The city has not done enough for this landmark yet.
    NotEarned,
    /// This landmark stands already.
    OnlyOne,
    /// A lighthouse belongs beside water.
    NotByWater,
    /// An observatory belongs on a hill.
    TooLow,
    /// The bank lends no more than this city can carry.
    OverLimit,
    /// There is no loan, or less is owed than that.
    NothingOwed,
    /// The road under a sign leads to the neighbour, and stays.
    Border,
}

#[derive(Clone, Debug)]
pub struct City {
    width: i32,
    height: i32,
    tiles: Vec<Tile>,
    /// Terrain height at tile corners, in steps, `(width + 1) * (height + 1)`.
    corners: Vec<u8>,
    /// Slots are reused, so indices stay valid while a building stands.
    buildings: Vec<Option<Building>>,
    tunnels: Vec<Tunnel>,
    fires: Vec<Fire>,
    disaster: Option<Disaster>,
    past: Option<disaster::Past>,
    repairs: Vec<Repair>,
    ruins: Vec<Ruin>,
    /// Follows from everything above, and is worked out again when that has changed.
    life: life::Life,
    stale: bool,
    /// Days since the city was founded.
    day: u32,
    funds: i64,
    loan: Option<bank::Loan>,
    /// Percent.
    tax: u8,
    /// State of the random numbers, saved so that a loaded city continues the same way.
    dice: u64,
    /// One entry per month, oldest first.
    history: Vec<Month>,
    name: String,
    /// Place in the region.
    plot: Option<(i32, i32)>,
    /// Which of the player's regions, counted from 1.
    region: u32,
    /// Where the sign towards each neighbour stands, counted along the edge, in the order of [`NEIGHBOURS`].
    signs: [Option<i32>; 4],
    /// Told by whoever knows the other cities, in the order of [`NEIGHBOURS`]. Not saved.
    neighbours: [Option<Neighbour>; 4],
    /// Landmarks do not have to be earned. Not saved.
    granted: bool,
}

impl City {
    /// A flat, empty, all-grass map.
    pub fn flat(width: i32, height: i32) -> Self {
        assert!(width > 0 && height > 0);
        Self {
            width,
            height,
            tiles: vec![
                Tile { ground: Ground::Grass, cover: Cover::Empty, zone: None };
                (width * height) as usize
            ],
            corners: vec![0; ((width + 1) * (height + 1)) as usize],
            buildings: Vec::new(),
            tunnels: Vec::new(),
            fires: Vec::new(),
            disaster: None,
            past: None,
            repairs: Vec::new(),
            ruins: Vec::new(),
            life: life::Life::default(),
            stale: true,
            day: 0,
            funds: STARTING_FUNDS,
            loan: None,
            tax: 7,
            dice: 1,
            history: Vec::new(),
            name: "Omarcity".into(),
            plot: None,
            region: 1,
            signs: [None; 4],
            neighbours: [const { None }; 4],
            granted: false,
        }
    }

    /// A map with a river, lakes, woods and hills. The same seed always gives the same map.
    pub fn generate(width: i32, height: i32, seed: u32) -> Self {
        let mut city = Self::flat(width, height);
        city.dice = seed as u64;
        city.name = town_name(seed);
        let phase = noise_hash(0, 0, seed) as f32 / u32::MAX as f32 * std::f32::consts::TAU;
        for y in 0..height {
            for x in 0..width {
                let (fx, fy) = (x as f32, y as f32);
                let bend = (fy * 0.07 + phase).sin() * 7.0 + (fy * 0.17 + phase * 2.0).sin() * 3.0;
                let river = (fx - width as f32 * 0.3 - bend).abs();
                let river_width = 2.2 + smooth_noise(fx, fy, 9.0, seed ^ 7) * 2.0;
                let lake = smooth_noise(fx, fy, 14.0, seed ^ 1);
                let i = city.index(Pos::new(x, y)).unwrap();
                if river < river_width || lake > 0.80 {
                    city.tiles[i].ground = Ground::Water;
                } else {
                    let woods = smooth_noise(fx, fy, 8.0, seed ^ 2);
                    let chance = noise_hash(x, y, seed ^ 3) as f32 / u32::MAX as f32;
                    if (woods > 0.62 && chance < 0.8) || chance < 0.025 {
                        city.tiles[i].cover = Cover::Trees;
                    }
                }
            }
        }
        city.grow_hills(seed);
        city.refresh();
        city
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    fn index(&self, p: Pos) -> Option<usize> {
        let inside = p.x >= 0 && p.y >= 0 && p.x < self.width && p.y < self.height;
        inside.then(|| (p.y * self.width + p.x) as usize)
    }

    pub fn tile(&self, p: Pos) -> Option<Tile> {
        self.index(p).map(|i| self.tiles[i])
    }

    /// Terrain height at the corner of a tile with the smallest x and y.
    pub fn corner(&self, p: Pos) -> Option<u8> {
        let inside = p.x >= 0 && p.y >= 0 && p.x <= self.width && p.y <= self.height;
        inside.then(|| self.corners[(p.y * (self.width + 1) + p.x) as usize])
    }

    pub fn building(&self, id: u32) -> Option<&Building> {
        self.buildings.get(id as usize)?.as_ref()
    }

    pub fn buildings(&self) -> impl Iterator<Item = &Building> {
        self.buildings.iter().flatten()
    }

    pub fn building_count(&self) -> usize {
        self.buildings().count()
    }

    pub fn day(&self) -> u32 {
        self.day
    }

    pub fn history(&self) -> &[Month] {
        &self.history
    }

    pub fn funds(&self) -> i64 {
        self.funds
    }

    /// For test towns and sandboxes. Real cities earn their money.
    pub fn set_funds(&mut self, funds: i64) {
        self.funds = funds;
    }

    pub fn tax(&self) -> u8 {
        self.tax
    }

    pub fn set_tax(&mut self, percent: u8) {
        self.tax = percent.min(HIGHEST_TAX);
    }

    pub fn cost(&self, command: &Command) -> i64 {
        match command {
            Command::Road(road, p) => self.road_cost(*road, *p),
            Command::Trees(_) | Command::Zone(..) => 5,
            Command::Bulldoze(_) => 2,
            Command::Tunnel(p) => self.tunnel_cost(*p),
            Command::Borrow(amount) => -amount,
            Command::Repay(amount) => *amount,
            Command::Build(Building { purpose: Use::Service(service), origin, size, .. }) => {
                service.price() + self.foundation_cost(*origin, *size)
            }
            Command::Build(Building { purpose: Use::Landmark(landmark), origin, size, .. }) => {
                landmark.price() + self.foundation_cost(*origin, *size)
            }
            Command::Shape(origin, size, up) => {
                self.shaping(*origin, *size, *up).map_or(0, |moves| Self::shaping_cost(moves.len()))
            }
            Command::Build(b) => {
                200 * (b.size.0 * b.size.1) as i64 * [1, 3, 8][b.level.clamp(1, 3) as usize - 1]
                    + self.foundation_cost(b.origin, b.size)
            }
        }
    }

    /// Whether a command would work, without doing it.
    pub fn check(&self, command: &Command) -> Result<(), Refused> {
        self.check_place(command)?;
        // A city in debt may still clear land, or it could be stuck for good.
        let bulldozing = matches!(command, Command::Bulldoze(_));
        if self.cost(command) > self.funds && !bulldozing { Err(Refused::TooExpensive) } else { Ok(()) }
    }

    fn check_place(&self, command: &Command) -> Result<(), Refused> {
        match command {
            Command::Road(road, p) => match self.tile(*p).ok_or(Refused::OutsideMap)?.cover {
                Cover::Empty | Cover::Trees => Ok(()),
                Cover::Road(now) if now < *road => Ok(()),
                _ => Err(Refused::Occupied),
            },
            Command::Trees(p) => {
                let tile = self.tile(*p).ok_or(Refused::OutsideMap)?;
                match (tile.ground, tile.cover) {
                    (Ground::Water, _) => Err(Refused::Water),
                    (_, Cover::Empty) => Ok(()),
                    _ => Err(Refused::Occupied),
                }
            }
            Command::Bulldoze(p) => {
                let tile = self.tile(*p).ok_or(Refused::OutsideMap)?;
                let bare = tile.cover == Cover::Empty && tile.zone.is_none() && self.ruin(*p).is_none();
                match self.sign_at(*p) {
                    _ if bare => Err(Refused::NothingThere),
                    Some(_) if matches!(tile.cover, Cover::Road(_)) => Err(Refused::Border),
                    _ => Ok(()),
                }
            }
            Command::Zone(p, zone) => {
                let tile = self.tile(*p).ok_or(Refused::OutsideMap)?;
                match (tile.ground, tile.cover) {
                    (Ground::Water, _) => Err(Refused::Water),
                    (_, Cover::Road(_) | Cover::Building(_)) => Err(Refused::Occupied),
                    _ if tile.zone == Some(*zone) || zone.is_public() => Err(Refused::Occupied),
                    _ => Ok(()),
                }
            }
            Command::Shape(origin, size, up) => self.shaping(*origin, *size, *up).map(drop),
            Command::Tunnel(p) => self.check_tunnel(*p),
            Command::Borrow(amount) => {
                if (1..=self.may_borrow()).contains(amount) {
                    Ok(())
                } else {
                    Err(Refused::OverLimit)
                }
            }
            Command::Repay(amount) => {
                let owed = self.loan.map_or(0, |loan| loan.owed);
                if (1..=owed).contains(amount) { Ok(()) } else { Err(Refused::NothingOwed) }
            }
            Command::Build(Building { origin, size, purpose, .. }) => {
                for p in footprint(*origin, *size) {
                    let tile = self.tile(p).ok_or(Refused::OutsideMap)?;
                    if tile.ground == Ground::Water {
                        return Err(Refused::Water);
                    }
                    if !matches!(tile.cover, Cover::Empty | Cover::Trees) {
                        return Err(Refused::Occupied);
                    }
                }
                if self.lot_level(*origin, *size).is_none() {
                    return Err(Refused::Sloped);
                }
                if let Use::Landmark(landmark) = purpose {
                    self.check_landmark(*landmark, *origin, *size)?;
                }
                Ok(())
            }
        }
    }

    /// Carries out a command, or changes nothing and says why not.
    pub fn apply(&mut self, command: Command) -> Result<(), Refused> {
        self.check(&command)?;
        self.funds -= self.cost(&command);
        match command {
            Command::Road(road, p) => {
                self.set_cover(p, Cover::Road(road));
                self.set_zone(p, None);
            }
            Command::Zone(p, zone) => self.set_zone(p, Some(zone)),
            Command::Trees(p) => self.set_cover(p, Cover::Trees),
            // The first pass clears what stands there, the next one clears the zone.
            Command::Bulldoze(p) => match self.tile(p).map(|t| t.cover) {
                Some(Cover::Building(id)) => self.remove(id),
                Some(Cover::Empty) if self.ruin(p).is_some() => self.set_cover(p, Cover::Empty),
                Some(Cover::Empty) => self.set_zone(p, None),
                _ => match self.tunnel_at(p) {
                    Some(tunnel) => self.fill_in(tunnel),
                    None => self.set_cover(p, Cover::Empty),
                },
            },
            Command::Build(building) => self.place(building),
            Command::Shape(origin, size, up) => self.move_land(self.shaping(origin, size, up)?),
            Command::Tunnel(p) => self.dig(p)?,
            Command::Borrow(amount) => self.lend(amount),
            Command::Repay(amount) => self.pay_back(amount),
        }
        Ok(())
    }

    fn place(&mut self, building: Building) {
        let (origin, size, purpose) = (building.origin, building.size, building.purpose);
        let id = self.buildings.iter().position(Option::is_none).unwrap_or(self.buildings.len());
        if id == self.buildings.len() {
            self.buildings.push(None);
        }
        self.buildings[id] = Some(building);
        for p in footprint(origin, size) {
            self.set_cover(p, Cover::Building(id as u32));
            self.set_zone(p, (!purpose.is_public()).then_some(purpose));
        }
    }

    /// Clears a building away. Its land keeps the zone.
    fn remove(&mut self, id: u32) {
        if let Some(b) = self.buildings[id as usize].take() {
            for p in footprint(b.origin, b.size) {
                self.set_cover(p, Cover::Empty);
            }
        }
    }

    fn set_zone(&mut self, p: Pos, zone: Option<Use>) {
        if let Some(i) = self.index(p) {
            self.tiles[i].zone = zone;
        }
    }

    fn set_cover(&mut self, p: Pos, cover: Cover) {
        self.stale = true;
        // Whatever comes next clears the rubble away.
        self.ruins.retain(|r| r.at != p);
        if let Some(i) = self.index(p) {
            self.tiles[i].cover = cover;
        }
    }
}

/// Every tile covered by something of `size` at `origin`.
pub fn footprint(origin: Pos, size: (i32, i32)) -> impl Iterator<Item = Pos> {
    (0..size.1).flat_map(move |dy| (0..size.0).map(move |dx| Pos::new(origin.x + dx, origin.y + dy)))
}

/// A well-mixed hash of a position. Also handy for picking stable per-tile variations.
pub fn noise_hash(x: i32, y: i32, seed: u32) -> u32 {
    let mut h = seed.wrapping_mul(0x9E37_79B9)
        ^ (x as u32).wrapping_mul(0x85EB_CA6B)
        ^ (y as u32).wrapping_mul(0xC2B2_AE35);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}

/// Value noise between 0 and 1.
fn smooth_noise(x: f32, y: f32, scale: f32, seed: u32) -> f32 {
    let (x, y) = (x / scale, y / scale);
    let (x0, y0) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (tx, ty) = (ease(x - x0), ease(y - y0));
    let at = |dx, dy| noise_hash(x0 as i32 + dx, y0 as i32 + dy, seed) as f32 / u32::MAX as f32;
    let top = at(0, 0) + (at(1, 0) - at(0, 0)) * tx;
    let bottom = at(0, 1) + (at(1, 1) - at(0, 1)) * tx;
    top + (bottom - top) * ty
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(x: i32, y: i32, size: (i32, i32)) -> Command {
        Command::Build(Building {
            recipe: "test".into(),
            origin: Pos::new(x, y),
            size,
            seed: 1,
            purpose: Use::Civic,
            level: 1,
            facing: None,
        })
    }

    #[test]
    fn roads_connect_to_their_neighbours() {
        let mut city = City::flat(5, 5);
        for (x, y) in [(2, 2), (2, 1), (3, 2)] {
            city.apply(Command::Road(Road::Street, Pos::new(x, y))).unwrap();
        }
        assert_eq!(city.road_mask(Pos::new(2, 2)), NORTH | EAST);
        assert_eq!(city.road_mask(Pos::new(2, 1)), SOUTH);
        assert_eq!(city.road_mask(Pos::new(3, 2)), WEST);
        city.apply(Command::Bulldoze(Pos::new(2, 1))).unwrap();
        assert_eq!(city.road_mask(Pos::new(2, 2)), EAST);
    }

    #[test]
    fn bulldozing_any_tile_removes_the_whole_building() {
        let mut city = City::flat(5, 5);
        city.apply(build(1, 1, (2, 3))).unwrap();
        assert_eq!(city.building_count(), 1);
        city.apply(Command::Bulldoze(Pos::new(2, 3))).unwrap();
        assert_eq!(city.building_count(), 0);
        assert!((0..25).all(|i| city.tile(Pos::new(i % 5, i / 5)).unwrap().cover == Cover::Empty));
    }

    #[test]
    fn refused_commands_change_nothing() {
        let mut city = City::flat(4, 4);
        city.apply(Command::Road(Road::Street, Pos::new(2, 2))).unwrap();
        assert_eq!(city.apply(build(1, 1, (2, 2))), Err(Refused::Occupied));
        assert_eq!(city.apply(build(3, 3, (2, 2))), Err(Refused::OutsideMap));
        assert_eq!(city.tile(Pos::new(1, 1)).unwrap().cover, Cover::Empty);
        assert_eq!(city.apply(Command::Bulldoze(Pos::new(0, 0))), Err(Refused::NothingThere));
        assert_eq!(city.building_count(), 0);
    }

    #[test]
    fn water_takes_roads_but_not_buildings() {
        let mut city = City::flat(3, 3);
        city.tiles[4].ground = Ground::Water;
        let middle = Pos::new(1, 1);
        assert_eq!(city.apply(build(1, 1, (1, 1))), Err(Refused::Water));
        assert_eq!(city.apply(Command::Trees(middle)), Err(Refused::Water));
        city.apply(Command::Road(Road::Street, middle)).unwrap();
        assert_eq!(
            city.tile(middle).unwrap(),
            Tile { ground: Ground::Water, cover: Cover::Road(Road::Street), zone: None }
        );
    }

    #[test]
    fn building_slots_are_reused() {
        let mut city = City::flat(4, 4);
        city.apply(build(0, 0, (1, 1))).unwrap();
        city.apply(build(1, 0, (1, 1))).unwrap();
        city.apply(Command::Bulldoze(Pos::new(0, 0))).unwrap();
        city.apply(build(2, 2, (1, 1))).unwrap();
        assert_eq!(city.tile(Pos::new(2, 2)).unwrap().cover, Cover::Building(0));
        assert_eq!(city.building(1).unwrap().origin, Pos::new(1, 0));
    }

    #[test]
    fn generated_maps_are_repeatable_and_mostly_land() {
        let (a, b) = (City::generate(64, 64, 5), City::generate(64, 64, 5));
        assert_eq!(a.tiles, b.tiles);
        let water = a.tiles.iter().filter(|t| t.ground == Ground::Water).count();
        assert!(water > 100 && water < 64 * 64 / 2, "{water} water tiles");
        assert_eq!(a.corners, b.corners);
    }

    #[test]
    fn commands_cost_money_and_need_it() {
        let mut city = City::flat(4, 4);
        city.apply(Command::Road(Road::Street, Pos::new(0, 0))).unwrap();
        assert_eq!(city.funds(), STARTING_FUNDS - 10);
        city.set_funds(9);
        assert_eq!(city.apply(Command::Road(Road::Street, Pos::new(1, 0))), Err(Refused::TooExpensive));
        assert_eq!((city.funds(), city.is_road(Pos::new(1, 0))), (9, false));
    }

    #[test]
    fn bulldozing_clears_the_building_first_and_the_zone_second() {
        let mut city = City::flat(4, 4);
        let p = Pos::new(1, 1);
        city.apply(Command::Zone(p, Use::Commercial)).unwrap();
        assert_eq!(city.apply(Command::Zone(p, Use::Commercial)), Err(Refused::Occupied));
        city.apply(Command::Trees(p)).unwrap();
        city.apply(Command::Bulldoze(p)).unwrap();
        assert_eq!(city.tile(p).unwrap().zone, Some(Use::Commercial));
        city.apply(Command::Bulldoze(p)).unwrap();
        assert_eq!(city.tile(p).unwrap().zone, None);
    }
}
