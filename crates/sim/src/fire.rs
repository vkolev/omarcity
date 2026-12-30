//! Fires: where they break out, how they end, and how they spread.

use crate::disaster::DRY;
use crate::growth::Change;
use crate::{Building, City, Cover, Pos, Service, Use, footprint};

/// Chance per day for a building of level 1 that no fire station reaches.
const RISK: f32 = 1.0 / 50_000.0;
/// Fire stations also prevent fires.
const PREVENTED: f32 = 0.35;
/// Days until firefighters are done, and how many more it takes them through the worst jam.
const DAYS_TO_PUT_OUT: f32 = 3.0;
const DAYS_IN_JAMS: f32 = 4.0;
/// Days until nothing is left where nobody comes.
const DAYS_TO_BURN: u8 = 12;
/// Chance per day to reach a building beside it, after the first days.
const SPREADS: f32 = 0.04;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fire {
    /// Origin of the burning building.
    pub at: Pos,
    pub days: u8,
}

fn can_burn(b: &Building) -> bool {
    // Public buildings look after themselves. Losing a stadium to bad luck would be no fun.
    !b.purpose.is_public()
}

impl City {
    pub fn fires(&self) -> &[Fire] {
        &self.fires
    }

    pub fn is_burning(&self, b: &Building) -> bool {
        self.fires.iter().any(|f| f.at == b.origin)
    }

    pub(crate) fn building_on(&self, p: Pos) -> Option<(u32, &Building)> {
        match self.tile(p)?.cover {
            Cover::Building(id) => Some((id, self.building(id)?)),
            _ => None,
        }
    }

    /// Whether every fire is in a building that can burn. Saves may have been edited.
    pub(crate) fn fires_are_sound(&self) -> bool {
        self.fires.iter().enumerate().all(|(i, f)| {
            self.building_on(f.at).is_some_and(|(_, b)| b.origin == f.at && can_burn(b))
                && self.fires[..i].iter().all(|other| other.at != f.at)
        })
    }

    pub(crate) fn burn(&mut self, residents: i64, changes: &mut Vec<Change>) {
        // What was torn down or replaced no longer burns.
        let mut fires = std::mem::take(&mut self.fires);
        fires.retain(|f| self.building_on(f.at).is_some_and(|(_, b)| b.origin == f.at && can_burn(b)));
        let mut spreading = Vec::new();
        let (more, faster) = if self.is_dry() { DRY } else { (1.0, 1.0) };
        let spreads = SPREADS * faster;
        for f in &mut fires {
            f.days += 1;
            if !self.is_reached(f.at, Service::Fire) && f.days > 3 && self.chance() < spreads {
                spreading.push(f.at);
            }
        }
        for at in spreading {
            let Some((_, b)) = self.building_on(at) else { continue };
            let around = footprint(Pos::new(at.x - 1, at.y - 1), (b.size.0 + 2, b.size.1 + 2));
            let beside: Vec<Pos> = around
                .filter_map(|p| self.building_on(p))
                .filter(|(_, b)| can_burn(b) && fires.iter().all(|f| f.at != b.origin))
                .map(|(_, b)| b.origin)
                .collect();
            if !beside.is_empty() {
                let next = beside[self.roll(beside.len())];
                fires.push(Fire { at: next, days: 0 });
            }
        }
        fires.retain(|f| {
            if self.is_reached(f.at, Service::Fire) {
                return (f.days as f32) < DAYS_TO_PUT_OUT + DAYS_IN_JAMS * self.jam(f.at);
            }
            let Some((id, b)) = self.building_on(f.at).filter(|_| f.days >= DAYS_TO_BURN) else {
                return true;
            };
            let people = b.people();
            changes.push(Change { at: f.at, purpose: b.purpose, people: -people });
            if self.is_dry() {
                self.mourn(people);
            }
            self.remove(id);
            false
        });
        self.fires = fires;

        // People expect firefighters from this size on, and that is when they are needed.
        if residents < Service::Fire.needed_at() {
            return;
        }
        let risk = |city: &City, b: &Building| {
            let kind = if b.purpose == Use::Industrial { 2.0 } else { 1.0 };
            let care = if city.is_reached(b.origin, Service::Fire) { PREVENTED } else { 1.0 };
            more * RISK * kind * care * b.level as f32
        };
        let mut luck = self.chance();
        let struck = self.buildings().filter(|b| can_burn(b)).find(|b| {
            luck -= risk(self, b);
            luck < 0.0
        });
        if let Some(at) = struck.map(|b| b.origin).filter(|at| self.fires.iter().all(|f| f.at != *at)) {
            self.fires.push(Fire { at, days: 0 });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Road};

    /// Two homes side by side, one of them burning.
    fn blaze(with_station: bool) -> City {
        let mut city = City::flat(20, 20);
        city.set_funds(100_000);
        (4..11).for_each(|x| city.apply(Command::Road(Road::Street, Pos::new(x, 6))).unwrap());
        let home = |x| Building {
            recipe: "a".into(),
            origin: Pos::new(x, 5),
            size: (1, 1),
            seed: 0,
            purpose: Use::Residential,
            level: 1,
            facing: None,
        };
        city.apply(Command::Build(home(5))).unwrap();
        city.apply(Command::Build(home(6))).unwrap();
        if with_station {
            let station =
                Building { purpose: Use::Service(Service::Fire), origin: Pos::new(9, 5), ..home(9) };
            city.apply(Command::Build(station)).unwrap();
        }
        city.fires.push(Fire { at: Pos::new(5, 5), days: 0 });
        city
    }

    #[test]
    fn firefighters_save_the_building_and_without_them_it_is_lost() {
        let mut city = blaze(true);
        let changes: Vec<Change> = (0..20).flat_map(|_| city.tick(&[])).collect();
        assert!(changes.is_empty() && city.fires().is_empty() && city.building_count() == 3);

        let mut city = blaze(false);
        let changes: Vec<Change> = (0..60).flat_map(|_| city.tick(&[])).collect();
        assert_eq!(changes[0], Change { at: Pos::new(5, 5), purpose: Use::Residential, people: -6 });
        assert!(city.fires().is_empty() && city.building_count() < 2);
    }

    #[test]
    fn fires_are_saved_and_wrong_ones_refused() {
        let mut city = blaze(false);
        city.tick(&[]);
        let text = city.to_text();
        assert!(text.contains("fire 5 5 1\n"), "{text}");
        let mut loaded = City::from_text(&text).unwrap();
        assert_eq!(loaded.fires(), city.fires());
        for _ in 0..30 {
            assert_eq!(loaded.tick(&[]), city.tick(&[]));
        }
        for wrong in ["fire 9 9 1\n", "fire 5 5\n", "fire 5 5 999\n", "fire 5 5 1\nfire 5 5 2\n"] {
            assert!(City::from_text(&text.replacen("fire 5 5 1\n", wrong, 1)).is_err(), "{wrong}");
        }
        // Tearing the house down ends the fire as well.
        city = blaze(false);
        city.apply(Command::Bulldoze(Pos::new(5, 5))).unwrap();
        city.tick(&[]);
        assert!(city.fires().is_empty());
    }
}
