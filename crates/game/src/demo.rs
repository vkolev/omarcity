//! A ready-made town, for looking at the art without building everything by hand.

use crate::library::Library;
use omarcity_sim::{Building, City, Command, Design, Facing, Pos, Road, Service, Use, footprint, noise_hash};

/// Like a grown building, a design as drawn looks at the nearest road.
fn facing(city: &City, origin: Pos, design: &Design) -> Option<Facing> {
    Some(
        city.facing_road(origin, design.size, &design.sides(false).expect("any design may stand as drawn")).0,
    )
}

pub fn town(library: &Library, city: &mut City, centre: Pos) {
    const REACH: i32 = 17;
    const BLOCK: i32 = 5;
    city.set_funds(i64::MAX / 4);
    let designs = library.designs();
    for a in -REACH..=REACH {
        for street in (-REACH..=REACH).filter(|s| s.rem_euclid(BLOCK) == 0) {
            // The two main roads cross in the middle. A refusal only means something is already there.
            let road = if street == 0 { Road::Avenue } else { Road::Street };
            let _ = city.apply(Command::Road(road, Pos::new(centre.x + a, centre.y + street)));
            let _ = city.apply(Command::Road(road, Pos::new(centre.x + street, centre.y + a)));
        }
    }
    let services = [(Service::Fire, 1, 1), (Service::Police, -4, -4), (Service::School, -4, 1)];
    let more = [(Service::Hospital, 1, -4), (Service::School, 6, 6), (Service::Fire, -9, -9)];
    for (service, dx, dy) in services.into_iter().chain(more) {
        if let Some(d) = designs.iter().find(|d| d.purpose == Use::Service(service)) {
            let origin = Pos::new(centre.x + dx, centre.y + dy);
            let (recipe, size, purpose, level) = (d.recipe.clone(), d.size, d.purpose, d.level);
            let facing = facing(city, origin, d);
            let _ = city.apply(Command::Build(Building {
                recipe,
                origin,
                size,
                seed: 0,
                purpose,
                level,
                facing,
            }));
        }
    }
    let sights = [
        ("town_hall", 3, 3),
        ("cinema", 1, 3),
        ("courthouse", 3, -2),
        ("city_offices", 1, -2),
        ("library", -2, -4),
        ("theater", -2, -2),
        ("museum", -4, 3),
        ("stadium", 6, 1),
        ("city_park", -9, 1),
        ("square", -6, -6),
    ];
    for (key, dx, dy) in sights {
        let d = designs.iter().find(|d| d.recipe == key).expect("built in");
        let origin = Pos::new(centre.x + dx, centre.y + dy);
        let (recipe, size, purpose, level) = (d.recipe.clone(), d.size, d.purpose, d.level);
        let facing = facing(city, origin, d);
        let _ =
            city.apply(Command::Build(Building { recipe, origin, size, seed: 0, purpose, level, facing }));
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
                    facing: facing(city, origin, d),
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

    /// Builds a town on a hill and writes it, for pictures:
    /// OMARCITY_TOWN=folder/omarcity/city.txt cargo test hill_town -- --ignored
    /// Then start the game with XDG_DATA_HOME=folder.
    #[test]
    #[ignore = "a tool for pictures, writes the file it is told to"]
    fn hill_town() {
        let path = std::env::var("OMARCITY_TOWN").expect("set OMARCITY_TOWN to a file to write");
        let library = Library::load();
        let mut city = City::generate(96, 96, 14);
        town(&library, &mut city, Pos::new(74, 32));
        let designs = library.designs();
        (0..1440).for_each(|_| drop(city.tick(&designs)));
        println!("{:?}", city.stats());
        std::fs::write(path, city.to_text()).unwrap();
    }

    /// Writes rows of buildings that each look north, east, south and west, for pictures. Used like
    /// `hill_town`, with `--continue --look 20x20 --zoom 2`.
    #[test]
    #[ignore = "a tool for pictures, writes the file it is told to"]
    fn turned_town() {
        let path = std::env::var("OMARCITY_TOWN").expect("set OMARCITY_TOWN to a file to write");
        let designs = Library::load().designs();
        let mut city = City::flat(40, 40);
        city.set_funds(1_000_000_000);
        let keys =
            ["cottage", "bungalow", "row_houses", "villa", "workshop", "police_station", "fire_station"];
        for (row, key) in keys.into_iter().enumerate() {
            let d = designs.iter().find(|d| d.recipe == key).expect("built in");
            for (column, facing) in Facing::ALL.into_iter().enumerate() {
                let origin = Pos::new(8 + 4 * column as i32, 4 + 4 * row as i32);
                let (recipe, purpose, level) = (d.recipe.clone(), d.purpose, d.level);
                let size = facing.lot(d.front, d.size);
                let b = Building { recipe, origin, size, seed: 0, purpose, level, facing: Some(facing) };
                city.apply(Command::Build(b)).unwrap();
            }
        }
        std::fs::write(path, city.to_text()).unwrap();
    }

    /// Writes a town with every kind of road and every landmark, for pictures. Used like `hill_town`.
    #[test]
    #[ignore = "a tool for pictures, writes the file it is told to"]
    fn landmark_town() {
        let path = std::env::var("OMARCITY_TOWN").expect("set OMARCITY_TOWN to a file to write");
        let designs = Library::load().designs();
        let mut city = City::generate(96, 96, 14);
        city.grant_landmarks();
        city.set_funds(1_000_000_000);
        let (left, top) = (32, 36);
        for (road, y) in [(Road::Highway, 0), (Road::Avenue, 8), (Road::Street, 16)] {
            for x in -12..30 {
                let _ = city.apply(Command::Road(road, Pos::new(left + x, top + y)));
            }
        }
        for (road, x) in [(Road::Street, 0), (Road::Avenue, 8), (Road::Highway, 16), (Road::Street, 24)] {
            for y in -6..22 {
                let _ = city.apply(Command::Road(road, Pos::new(left + x, top + y)));
            }
        }
        let everywhere = || footprint(Pos::new(0, 0), (city.width(), city.height()));
        // As close to the middle as each one's rules allow.
        let mut places: Vec<Pos> = everywhere().collect();
        places.sort_by_key(|p| (p.x - left - 8).pow(2) + (p.y - top - 6).pow(2));
        for d in designs.iter().filter(|d| matches!(d.purpose, Use::Landmark(_))) {
            let built = places.iter().find(|origin| {
                let (recipe, size, purpose, level) = (d.recipe.clone(), d.size, d.purpose, d.level);
                let b = Building { recipe, origin: **origin, size, seed: 0, purpose, level, facing: None };
                city.apply(Command::Build(b)).is_ok()
            });
            println!("{} at {built:?}", d.recipe);
        }
        for p in footprint(Pos::new(left - 6, top - 5), (34, 26)) {
            let zone = match p.x - left {
                ..12 => Use::Residential,
                12..18 => Use::Commercial,
                _ => Use::Industrial,
            };
            let _ = city.apply(Command::Zone(p, zone));
        }
        (0..720).for_each(|_| drop(city.tick(&designs)));
        std::fs::write(path, city.to_text()).unwrap();
    }

    /// Continues any save with the current rules: OMARCITY_SAVE=copy.txt cargo test replay -- --ignored
    /// With OMARCITY_BUILD=stadium,theater it first builds those wherever they fit.
    /// With OMARCITY_STATIONS=2 it first buys that many of each service, where they reach most people.
    #[test]
    #[ignore = "a tool for tuning with real cities, reads the file and never writes it"]
    fn replay() {
        let path = std::env::var("OMARCITY_SAVE").expect("set OMARCITY_SAVE to a copy of a save");
        let mut city = City::from_text(&std::fs::read_to_string(path).unwrap()).unwrap();
        let designs = Library::load().designs();
        println!("start {:?} funds {}", city.stats(), city.funds());
        let stations = std::env::var("OMARCITY_STATIONS").map_or(0, |n| n.parse().unwrap());
        for service in (0..stations).flat_map(|_| Service::ALL) {
            let d = designs.iter().find(|d| d.purpose == Use::Service(service)).unwrap();
            let station = |origin| {
                let (recipe, size, purpose, level) = (d.recipe.clone(), d.size, d.purpose, d.level);
                Building { recipe, origin, size, seed: 0, purpose, level, facing: None }
            };
            let homes: Vec<(Pos, i64)> = city
                .buildings()
                .filter(|b| b.purpose == Use::Residential && !city.is_served(b.origin, service))
                .map(|b| (b.origin, b.people()))
                .collect();
            let gain = |b: &Building| -> i64 {
                homes.iter().filter(|(p, _)| b.serves(*p, service)).map(|(_, n)| n).sum()
            };
            let everywhere = footprint(Pos::new(0, 0), (city.width(), city.height()));
            let best = everywhere
                .map(station)
                .filter(|b| city.check(&Command::Build(b.clone())).is_ok())
                .max_by_key(gain)
                .expect("room for a station");
            println!("{service:?} at {:?} reaches {} more", best.origin, gain(&best));
            city.apply(Command::Build(best)).unwrap();
        }
        let wishes = std::env::var("OMARCITY_BUILD").unwrap_or_default();
        for key in wishes.split(',').filter(|k| !k.is_empty()) {
            let d = designs.iter().find(|d| d.recipe == key).expect("a recipe");
            let built = footprint(Pos::new(0, 0), (city.width(), city.height())).any(|origin| {
                let (recipe, size, purpose, level) = (d.recipe.clone(), d.size, d.purpose, d.level);
                city.apply(Command::Build(Building {
                    recipe,
                    origin,
                    size,
                    seed: 0,
                    purpose,
                    level,
                    facing: None,
                }))
                .is_ok()
            });
            println!("{key}: {}", if built { "built" } else { "no room or money" });
        }
        let (mut fires, mut lost) = (0, 0);
        for month in 1..=36 {
            for _ in 0..30 {
                let burning: Vec<Pos> = city.fires().iter().map(|f| f.at).collect();
                let news = city.tick(&designs);
                fires += city.fires().iter().filter(|f| !burning.contains(&f.at)).count();
                lost += news.iter().filter(|c| c.people < 0 && burning.contains(&c.at)).count();
            }
            if month % 6 == 0 {
                println!("month {month} {:?} funds {} fires {fires} lost {lost}", city.stats(), city.funds());
            }
        }
    }
}
