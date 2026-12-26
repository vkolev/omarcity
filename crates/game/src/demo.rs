//! A ready-made town, for looking at the art without building everything by hand.

use crate::library::Library;
use omarcity_sim::{Building, City, Command, Pos, Use, footprint, noise_hash};

pub fn town(library: &Library, city: &mut City, centre: Pos) {
    const REACH: i32 = 17;
    const BLOCK: i32 = 5;
    city.set_funds(i64::MAX / 4);
    let designs = library.designs();
    for a in -REACH..=REACH {
        for street in (-REACH..=REACH).filter(|s| s.rem_euclid(BLOCK) == 0) {
            // A refusal only means something is already there.
            let _ = city.apply(Command::Road(Pos::new(centre.x + a, centre.y + street)));
            let _ = city.apply(Command::Road(Pos::new(centre.x + street, centre.y + a)));
        }
    }
    for dy in -REACH..REACH {
        for dx in -REACH..REACH {
            let origin = Pos::new(centre.x + dx, centre.y + dy);
            let roll = noise_hash(origin.x, origin.y, 77);
            let distance = ((dx * dx + dy * dy) as f32).sqrt();
            if roll % 100 < (distance * 2.6) as u32 {
                continue;
            }
            let zone = match roll / 100 % 20 {
                0 => Use::Civic,
                _ if dx > 0 && dy < -2 => Use::Industrial,
                n if distance < 9.0 && n < 10 => Use::Commercial,
                _ => Use::Residential,
            };
            // Tall things in the middle, small things further out.
            let (sparsest, densest) = match distance {
                d if d < 5.0 => (2, 3),
                d if d < 9.0 => (1, 2),
                _ => (1, 1),
            };
            let mut fitting: Vec<_> = designs
                .iter()
                .filter(|d| {
                    d.purpose == zone && (zone == Use::Civic || (sparsest..=densest).contains(&d.level))
                })
                .collect();
            if zone != Use::Civic {
                // Most land stays zoned and empty for a while, so there is something to watch.
                let _ = city.apply(Command::Zone(origin, zone));
            }
            if fitting.is_empty() {
                continue;
            }
            let start = (roll / 1000) as usize % fitting.len();
            fitting.rotate_left(start);
            for d in fitting {
                let building = Building {
                    recipe: d.recipe.clone(),
                    origin,
                    size: d.size,
                    seed: roll >> 8,
                    purpose: zone,
                    level: d.level,
                };
                let free = footprint(origin, d.size).all(|p| !city.is_road(p));
                if free && city.apply(Command::Build(building)).is_ok() {
                    break;
                }
            }
        }
    }
    city.set_funds(50_000);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demo_town_is_healthy() {
        let library = Library::load();
        let mut city = City::generate(96, 96, 4);
        town(&library, &mut city, Pos::new(48, 48));
        let (designs, before) = (library.designs(), city.stats());
        (0..1080).for_each(|_| drop(city.tick(&designs)));
        let after = city.stats();
        assert!(after.residents > before.residents, "{before:?}\n{after:?}");
        assert!(after.income > after.upkeep && city.funds() > 50_000, "{after:?} {}", city.funds());
    }

    /// Continues any save with the current rules: OMARCITY_SAVE=copy.txt cargo test replay -- --ignored
    #[test]
    #[ignore = "a tool for tuning with real cities, reads the file and never writes it"]
    fn replay() {
        let path = std::env::var("OMARCITY_SAVE").expect("set OMARCITY_SAVE to a copy of a save");
        let mut city = City::from_text(&std::fs::read_to_string(path).unwrap()).unwrap();
        let designs = Library::load().designs();
        println!("start {:?} funds {}", city.stats(), city.funds());
        for month in 1..=36 {
            (0..30).for_each(|_| drop(city.tick(&designs)));
            if month % 6 == 0 {
                println!("month {month} {:?} funds {}", city.stats(), city.funds());
            }
        }
    }
}
