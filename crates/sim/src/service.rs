//! Fire stations, police, schools and hospitals: what they cost, how far they reach, who needs them.

use crate::{Building, City, Pos, Use};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Service {
    Fire,
    Police,
    School,
    Hospital,
}

impl Service {
    /// In the order a growing city asks for them.
    pub const ALL: [Service; 4] = [Service::Fire, Service::Police, Service::School, Service::Hospital];

    /// People in the city before anybody misses this service.
    pub fn needed_at(self) -> i64 {
        [300, 500, 700, 1500][self as usize]
    }

    /// In tiles, from the middle of the building.
    pub fn reach(self) -> f32 {
        [11.0, 13.0, 10.0, 18.0][self as usize]
    }

    pub fn price(self) -> i64 {
        [1_200, 1_500, 2_000, 5_000][self as usize]
    }

    /// Per month.
    pub fn upkeep(self) -> i64 {
        [70, 80, 100, 220][self as usize]
    }

    /// Homes care about everything. Work places only need to be safe.
    fn matters_to(self, zone: Use) -> bool {
        match zone {
            Use::Residential => true,
            Use::Commercial | Use::Industrial => matches!(self, Service::Fire | Service::Police),
            _ => false,
        }
    }
}

impl Building {
    /// Whether this building provides a service to a tile.
    pub fn serves(&self, p: Pos, service: Service) -> bool {
        if self.purpose != Use::Service(service) {
            return false;
        }
        // Twice the distance between the middles, to stay with whole numbers.
        let dx = (2 * p.x + 1 - 2 * self.origin.x - self.size.0) as f32;
        let dy = (2 * p.y + 1 - 2 * self.origin.y - self.size.1) as f32;
        dx * dx + dy * dy <= 4.0 * service.reach() * service.reach()
    }
}

impl City {
    pub fn is_served(&self, p: Pos, service: Service) -> bool {
        self.buildings().any(|b| b.serves(p, service) && self.is_open(b))
    }

    /// Services that a place should have by now but does not.
    pub fn missing(&self, p: Pos, zone: Use, residents: i64) -> Vec<Service> {
        Service::ALL
            .into_iter()
            .filter(|s| s.matters_to(zone) && residents >= s.needed_at() && !self.is_served(p, *s))
            .collect()
    }

    /// The share of residents that each service reaches, from 0 to 1.
    pub(crate) fn coverage(&self) -> [f32; 4] {
        let stations: Vec<&Building> =
            self.buildings().filter(|b| matches!(b.purpose, Use::Service(_)) && self.is_open(b)).collect();
        let mut reached = [0; 4];
        let mut everyone = 0;
        for home in self.buildings().filter(|b| b.purpose == Use::Residential) {
            everyone += home.people();
            for service in Service::ALL {
                if stations.iter().any(|s| s.serves(home.origin, service)) {
                    reached[service as usize] += home.people();
                }
            }
        }
        reached.map(|n| if everyone == 0 { 0.0 } else { n as f32 / everyone as f32 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Command;

    fn station(service: Service, x: i32, y: i32) -> Building {
        let purpose = Use::Service(service);
        Building {
            recipe: "s".into(),
            origin: Pos::new(x, y),
            size: (2, 2),
            seed: 0,
            purpose,
            level: 1,
            facing: None,
        }
    }

    #[test]
    fn services_reach_the_same_distance_on_every_side() {
        let mut city = City::flat(60, 60);
        city.apply(Command::Build(station(Service::School, 29, 29))).unwrap();
        for d in 0..29 {
            let sides = [(30 + d, 30), (29 - d, 30), (30, 30 + d), (30, 29 - d)];
            let served = sides.map(|(x, y)| city.is_served(Pos::new(x, y), Service::School));
            assert!(served.iter().all(|s| *s == served[0]), "{d}: {served:?}");
        }
        assert!(city.is_served(Pos::new(38, 30), Service::School));
        assert!(!city.is_served(Pos::new(45, 30), Service::School));
        assert!(!city.is_served(Pos::new(30, 30), Service::Fire));
    }

    #[test]
    fn only_large_cities_miss_services_and_only_where_it_matters() {
        let mut city = City::flat(60, 60);
        let p = Pos::new(10, 10);
        assert!(city.missing(p, Use::Residential, 100).is_empty());
        assert_eq!(city.missing(p, Use::Residential, 9000), Service::ALL);
        assert_eq!(city.missing(p, Use::Industrial, 9000), [Service::Fire, Service::Police]);
        city.apply(Command::Build(station(Service::Fire, 12, 12))).unwrap();
        assert_eq!(city.missing(p, Use::Industrial, 9000), [Service::Police]);
    }
}
