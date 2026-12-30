//! Cities as text. Saves may be old, damaged or edited by hand, so loading trusts nothing.

use crate::disaster::{Past, WARNING};
use crate::growth::{LONGEST_HISTORY, Month};
use crate::{
    Building, City, Cover, Disaster, DisasterKind, Facing, Fire, Ground, HIGHEST, HIGHEST_TAX, Landmark, Pos,
    Repair, Road, Ruin, Service, Tunnel, Use, footprint, town_name,
};
use std::fmt::Write;

/// Raise this when the format changes, and keep reading every older one.
///
/// 2: monthly history. 3: services. 4: name and place in the region.
/// 5: government and culture. 6: heights. 7: tunnels. 8: fires. 9: avenues, highways and landmarks.
/// 10: disasters. 11: buildings that turn. 12: loans, several regions and signs.
const VERSION: u32 = 12;
const LARGEST_MAP: i32 = 1024;

fn use_letter(purpose: Use) -> char {
    match purpose {
        Use::Residential => 'R',
        Use::Commercial => 'C',
        Use::Industrial => 'I',
        Use::Civic => 'V',
        Use::Service(Service::Fire) => 'F',
        Use::Service(Service::Police) => 'P',
        Use::Service(Service::School) => 'S',
        Use::Service(Service::Hospital) => 'H',
        Use::Government => 'G',
        Use::Culture => 'U',
        Use::Landmark(landmark) => (b'1' + landmark as u8) as char,
    }
}

fn letter_use(letter: char) -> Option<Use> {
    [Use::Residential, Use::Commercial, Use::Industrial, Use::Civic, Use::Government, Use::Culture]
        .into_iter()
        .chain(Service::ALL.map(Use::Service))
        .chain(Landmark::ALL.map(Use::Landmark))
        .find(|u| use_letter(*u) == letter)
}

impl City {
    pub fn to_text(&self) -> String {
        let mut out = format!(
            "omarcity {VERSION}\nsize {} {}\nday {}\nfunds {}\ntax {}\ndice {}\n",
            self.width, self.height, self.day, self.funds, self.tax, self.dice
        );
        writeln!(out, "name {}", self.name).expect("writing to a string");
        if let Some((x, y)) = self.plot {
            writeln!(out, "region {}\nplot {x} {y}", self.region).expect("writing to a string");
        }
        for (side, along) in self.signs().iter().enumerate() {
            if let Some(along) = along {
                writeln!(out, "sign {side} {along}").expect("writing to a string");
            }
        }
        if let Some(loan) = self.loan {
            writeln!(out, "loan {} {}", loan.owed, loan.months).expect("writing to a string");
        }
        for m in &self.history {
            writeln!(out, "month {} {} {}", m.residents, m.jobs, m.funds).expect("writing to a string");
        }
        // Two letters per tile: land and what covers it, then the zone.
        for row in self.tiles.chunks(self.width as usize) {
            out.push_str("row ");
            for tile in row {
                out.push(match (tile.ground, tile.cover) {
                    (Ground::Grass, Cover::Road(road)) => ['r', 'a', 'h'][road as usize],
                    (Ground::Water, Cover::Road(road)) => ['b', 'A', 'H'][road as usize],
                    (Ground::Grass, Cover::Trees) => 't',
                    (Ground::Grass, _) => '.',
                    (Ground::Water, _) => '~',
                });
                out.push(tile.zone.map_or('.', use_letter));
            }
            out.push('\n');
        }
        // One digit per corner, going on with letters after 9. Flat cities leave it out.
        if self.corners.iter().any(|h| *h > 0) {
            for row in self.corners.chunks(self.width as usize + 1) {
                out.push_str("land ");
                out.extend(row.iter().map(|h| char::from_digit(*h as u32, 36).expect("below 36")));
                out.push('\n');
            }
        }
        for t in self.tunnels() {
            writeln!(out, "tunnel {} {} {} {}", t.from.x, t.from.y, t.to.x, t.to.y)
                .expect("writing to a string");
        }
        for b in self.buildings() {
            let (o, s, letter) = (b.origin, b.size, use_letter(b.purpose));
            let facing = b.facing.map_or('-', |f| FACINGS[f as usize]);
            // The recipe comes last, because its name may contain spaces.
            writeln!(
                out,
                "building {} {} {} {} {letter} {} {} {facing} {}",
                o.x, o.y, s.0, s.1, b.level, b.seed, b.recipe
            )
            .expect("writing to a string cannot fail");
        }
        if let Some(d) = &self.disaster {
            let letter = ['D', 'F', 'T'][d.kind as usize];
            let (from, to) = (d.from, d.to);
            writeln!(
                out,
                "disaster {letter} {} {} {} {} {} {} {} {}",
                from.x, from.y, to.x, to.y, d.days, d.lost, d.spare, d.residents
            )
            .expect("writing to a string");
        }
        if let Some(past) = &self.past {
            writeln!(out, "past {} {}", past.day, past.residents).expect("writing to a string");
        }
        for r in &self.repairs {
            writeln!(out, "repair {} {} {}", r.at.x, r.at.y, r.days).expect("writing to a string");
        }
        for r in &self.ruins {
            let letter = r.road.map_or('.', |road| ['r', 'a', 'h'][road as usize]);
            writeln!(out, "ruin {} {} {letter}", r.at.x, r.at.y).expect("writing to a string");
        }
        for f in self.fires() {
            writeln!(out, "fire {} {} {}", f.at.x, f.at.y, f.days).expect("writing to a string");
        }
        out
    }

    pub fn from_text(text: &str) -> Result<City, String> {
        let mut lines = text.lines().enumerate();
        let version = lines.next().and_then(|(_, l)| l.strip_prefix("omarcity ")?.parse::<u32>().ok());
        match version {
            Some(1..=VERSION) => {}
            Some(v) if v > VERSION => return Err("this city was saved by a newer version".into()),
            _ => return Err("this is not an Omarcity save".into()),
        }
        let mut city: Option<City> = None;
        let (mut rows, mut heights) = (0, 0);
        let mut named = false;
        for (number, line) in lines {
            let bad = || format!("line {} is damaged", number + 1);
            let (word, rest) = line.split_once(' ').ok_or_else(bad)?;
            if word == "size" {
                let (w, h) = rest.split_once(' ').ok_or_else(bad)?;
                let side = |v: &str| v.parse().ok().filter(|n| (1..=LARGEST_MAP).contains(n));
                city = Some(City::flat(side(w).ok_or_else(bad)?, side(h).ok_or_else(bad)?));
                (rows, heights) = (0, 0);
                continue;
            }
            let city = city.as_mut().ok_or_else(bad)?;
            match word {
                "day" => city.day = rest.parse().ok().filter(|d| *d < u32::MAX / 2).ok_or_else(bad)?,
                "funds" => {
                    let sane = |f: &i64| f.unsigned_abs() < 1 << 50;
                    city.funds = rest.parse().ok().filter(sane).ok_or_else(bad)?;
                }
                "tax" => city.tax = rest.parse().ok().filter(|t| *t <= HIGHEST_TAX).ok_or_else(bad)?,
                "dice" => city.dice = rest.parse().map_err(|_| bad())?,
                "name" => {
                    named = city.rename(rest);
                    if !named {
                        return Err(bad());
                    }
                }
                "region" => {
                    if !rest.parse().is_ok_and(|region| city.join(region)) {
                        return Err(bad());
                    }
                }
                "plot" => {
                    let place =
                        rest.split_once(' ').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)));
                    if !place.is_some_and(|place| city.settle(place)) {
                        return Err(bad());
                    }
                }
                "sign" => {
                    let (side, along) = rest.split_once(' ').ok_or_else(bad)?;
                    let (side, along) = side.parse().ok().zip(along.parse().ok()).ok_or_else(bad)?;
                    if !city.put_sign(side, along) {
                        return Err(bad());
                    }
                }
                "loan" if city.loan.is_none() => {
                    let (owed, months) = rest.split_once(' ').ok_or_else(bad)?;
                    let (owed, months) = owed.parse().ok().zip(months.parse().ok()).ok_or_else(bad)?;
                    if !city.owe(owed, months) {
                        return Err(bad());
                    }
                }
                "month" => {
                    let numbers: Option<Vec<i64>> = rest.split(' ').map(|n| n.parse().ok()).collect();
                    let sane = |n: &i64| n.unsigned_abs() < 1 << 50;
                    match numbers.as_deref() {
                        Some(&[residents, jobs, funds])
                            if city.history.len() < LONGEST_HISTORY
                                && [residents, jobs, funds].iter().all(sane) =>
                        {
                            city.history.push(Month { residents, jobs, funds });
                        }
                        _ => return Err(bad()),
                    }
                }
                "row" => {
                    let letters: Vec<char> = rest.chars().collect();
                    if letters.len() != city.width as usize * 2 || rows == city.height {
                        return Err(bad());
                    }
                    for (x, pair) in letters.chunks(2).enumerate() {
                        let tile = &mut city.tiles[(rows * city.width) as usize + x];
                        (tile.ground, tile.cover) = match pair[0] {
                            'r' => (Ground::Grass, Cover::Road(Road::Street)),
                            'a' => (Ground::Grass, Cover::Road(Road::Avenue)),
                            'h' => (Ground::Grass, Cover::Road(Road::Highway)),
                            'b' => (Ground::Water, Cover::Road(Road::Street)),
                            'A' => (Ground::Water, Cover::Road(Road::Avenue)),
                            'H' => (Ground::Water, Cover::Road(Road::Highway)),
                            't' => (Ground::Grass, Cover::Trees),
                            '.' => (Ground::Grass, Cover::Empty),
                            '~' => (Ground::Water, Cover::Empty),
                            _ => return Err(bad()),
                        };
                        tile.zone = match pair[1] {
                            '.' => None,
                            letter => Some(letter_use(letter).filter(|u| !u.is_public()).ok_or_else(bad)?),
                        };
                    }
                    rows += 1;
                }
                "land" => {
                    let row: Option<Vec<u8>> =
                        rest.chars().map(|c| Some(c.to_digit(36)? as u8).filter(|h| *h <= HIGHEST)).collect();
                    let width = city.width as usize + 1;
                    let row = row.filter(|r| r.len() == width && heights <= city.height).ok_or_else(bad)?;
                    let start = heights as usize * width;
                    city.corners[start..start + width].copy_from_slice(&row);
                    heights += 1;
                }
                "fire" => {
                    let numbers: Option<Vec<i32>> = rest.split(' ').map(|n| n.parse().ok()).collect();
                    let Some(&[x, y, days]) = numbers.as_deref() else { return Err(bad()) };
                    let days = u8::try_from(days).ok().filter(|d| *d < 100).ok_or_else(bad)?;
                    if city.fires.len() >= city.tiles.len() {
                        return Err(bad());
                    }
                    city.fires.push(Fire { at: Pos::new(x, y), days });
                }
                "disaster" if city.disaster.is_none() => {
                    city.disaster = Some(parse_disaster(rest).ok_or_else(bad)?);
                }
                "past" => {
                    let (day, residents) = rest.split_once(' ').ok_or_else(bad)?;
                    let residents = residents.parse().ok().filter(|n| (0..1 << 50).contains(n));
                    let (day, residents) = day.parse().ok().zip(residents).ok_or_else(bad)?;
                    city.past = Some(Past { day, residents });
                }
                "ruin" => {
                    let parts: Vec<&str> = rest.split(' ').collect();
                    let &[x, y, letter] = parts.as_slice() else { return Err(bad()) };
                    let road = match letter {
                        "." => None,
                        "r" => Some(Road::Street),
                        "a" => Some(Road::Avenue),
                        "h" => Some(Road::Highway),
                        _ => return Err(bad()),
                    };
                    let (x, y) = x.parse().ok().zip(y.parse().ok()).ok_or_else(bad)?;
                    if city.ruins.len() >= city.tiles.len() {
                        return Err(bad());
                    }
                    city.ruins.push(Ruin { at: Pos::new(x, y), road });
                }
                "repair" => {
                    let numbers: Option<Vec<i32>> = rest.split(' ').map(|n| n.parse().ok()).collect();
                    let Some(&[x, y, days]) = numbers.as_deref() else { return Err(bad()) };
                    let days = u8::try_from(days).map_err(|_| bad())?;
                    if city.repairs.len() >= city.tiles.len() {
                        return Err(bad());
                    }
                    city.repairs.push(Repair { at: Pos::new(x, y), days });
                }
                "tunnel" => {
                    let numbers: Option<Vec<i32>> = rest.split(' ').map(|n| n.parse().ok()).collect();
                    let Some(&[a, b, c, d]) = numbers.as_deref() else { return Err(bad()) };
                    let (from, to) = (Pos::new(a, b), Pos::new(c, d));
                    // Checked again below, but this many can never be right.
                    let few = city.tunnels.len() < city.tiles.len();
                    if !few || city.tile(from).is_none() || city.tile(to).is_none() {
                        return Err(bad());
                    }
                    city.tunnels.push(Tunnel { from, to });
                }
                "building" => {
                    let turns = version >= Some(11);
                    let mut building = parse_building(rest, turns).ok_or_else(bad)?;
                    // Before version 5 a town hall was only decoration.
                    if version < Some(5) && building.recipe == "town_hall" {
                        building.purpose = Use::Government;
                    }
                    let fits = rows == city.height
                        && footprint(building.origin, building.size).all(|p| {
                            city.tile(p).is_some_and(|t| t.ground == Ground::Grass && t.cover == Cover::Empty)
                        });
                    if !fits {
                        return Err(bad());
                    }
                    city.place(building);
                }
                _ => return Err(bad()),
            }
        }
        // Cities from before version 4 get a name now, and keep it from the next save on.
        if let Some(city) = city.as_mut().filter(|_| !named) {
            city.name = town_name(city.dice as u32);
        }
        let city = city.filter(|c| rows == c.height && (heights == 0 || heights == c.height + 1));
        let mut city = city.ok_or("the file is incomplete")?;
        if !city.fires_are_sound() {
            return Err("a fire is damaged".into());
        }
        if !city.disasters_are_sound() {
            return Err("a disaster is damaged".into());
        }
        if !city.tunnels_are_sound() {
            return Err("a tunnel is damaged".into());
        }
        if !city.land_is_sound() {
            return Err("the heights of the land are damaged".into());
        }
        city.refresh();
        Ok(city)
    }
}

fn parse_disaster(text: &str) -> Option<Disaster> {
    let (letter, rest) = text.split_once(' ')?;
    let kind = DisasterKind::ALL[["D", "F", "T"].iter().position(|l| *l == letter)?];
    let numbers: Option<Vec<i64>> = rest.split(' ').map(|n| n.parse().ok()).collect();
    let &[a, b, c, d, days, lost, spare, residents] = numbers?.as_slice() else { return None };
    // The path of a tornado may begin and end beyond the map.
    let near = |v: i64| i32::try_from(v).ok().filter(|v| v.abs() <= 2 * LARGEST_MAP);
    let days = i32::try_from(days).ok().filter(|d| (-WARNING..kind.length()).contains(d))?;
    let sane = [lost, spare, residents].iter().all(|n| n.unsigned_abs() < 1 << 40);
    let (from, to) = (Pos::new(near(a)?, near(b)?), Pos::new(near(c)?, near(d)?));
    sane.then_some(Disaster { kind, from, to, days, lost, spare, residents })
}

/// Letters for facings in saves, in the order of [`Facing`]. A building that stands as drawn has `-`.
const FACINGS: [char; 4] = ['N', 'E', 'S', 'W'];

/// Saves from version 11 on say where a building looks.
fn parse_building(text: &str, turns: bool) -> Option<Building> {
    let mut parts = text.splitn(if turns { 9 } else { 8 }, ' ');
    let mut number = || parts.next()?.parse::<i32>().ok().filter(|n| (0..=LARGEST_MAP).contains(n));
    let (x, y, w, h) = (number()?, number()?, number()?, number()?);
    let mut letters = parts.next()?.chars();
    let purpose = letter_use(letters.next()?).filter(|_| letters.next().is_none())?;
    let level = parts.next()?.parse().ok().filter(|l| (1..=3).contains(l))?;
    let seed = parts.next()?.parse().ok()?;
    let facing = match turns {
        false => None,
        true => match parts.next()? {
            "-" => None,
            letter => Some(Facing::ALL[FACINGS.iter().position(|f| letter == f.to_string())?]),
        },
    };
    let recipe = parts.next().filter(|r| !r.is_empty())?.to_string();
    let good_size = (1..=16).contains(&w) && (1..=16).contains(&h);
    good_size.then_some(Building {
        recipe,
        origin: Pos::new(x, y),
        size: (w, h),
        seed,
        purpose,
        level,
        facing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, growth::Design};

    fn lived_in() -> (City, Vec<Design>) {
        let mut city = City::generate(40, 40, 3);
        for p in footprint(Pos::new(0, 0), (40, 40)) {
            let zone = if p.x < 25 { Use::Residential } else { Use::Industrial };
            // Water refuses zones, which is fine here.
            let _ = city.apply(if p.y % 4 == 0 {
                Command::Road(Road::Street, p)
            } else {
                Command::Zone(p, zone)
            });
        }
        let design = |purpose, size| Design {
            recipe: "my house".into(),
            purpose,
            size,
            level: 1,
            front: Facing::South,
        };
        let designs = vec![design(Use::Residential, (2, 1)), design(Use::Industrial, (1, 1))];
        (0..400).for_each(|_| drop(city.tick(&designs)));
        assert!(city.building_count() > 20);
        (city, designs)
    }

    #[test]
    fn a_loaded_city_is_the_same_and_continues_the_same() {
        let (mut city, designs) = lived_in();
        assert!(city.rename("New  York") && city.settle((2, 0)) && city.join(3));
        let mut loaded = City::from_text(&city.to_text()).unwrap();
        assert_eq!(loaded.to_text(), city.to_text());
        assert_eq!((loaded.name(), loaded.plot(), loaded.region()), ("New  York", Some((2, 0)), 3));
        let older = city.to_text().replace("region 3\n", "");
        assert_eq!(City::from_text(&older).unwrap().region(), 1, "before there were several");
        for _ in 0..200 {
            city.tick(&designs);
            loaded.tick(&designs);
        }
        assert_eq!(loaded.stats(), city.stats());
        assert_eq!(loaded.funds(), city.funds());
    }

    #[test]
    fn buildings_keep_where_they_look() {
        let (city, _) = lived_in();
        assert!(city.buildings().all(|b| b.facing.is_some()));
        let text = city.to_text();
        // Version 10 had no facing: the eighth word of each building line.
        let older: Vec<String> = text
            .replacen(&format!("omarcity {VERSION}"), "omarcity 10", 1)
            .lines()
            .map(|line| match line.strip_prefix("building ") {
                Some(rest) => {
                    let mut words: Vec<&str> = rest.splitn(9, ' ').collect();
                    words.remove(7);
                    format!("building {}", words.join(" "))
                }
                None => line.to_string(),
            })
            .collect();
        let loaded = City::from_text(&older.join("\n")).unwrap();
        assert_eq!(loaded.building_count(), city.building_count());
        assert!(loaded.buildings().all(|b| b.facing.is_none()));
        assert!(loaded.to_text().contains(" - my house"));
        let line = text.lines().find(|l| l.starts_with("building ")).unwrap();
        let wrong = line.replacen(" my house", "", 1);
        let (head, facing) = wrong.rsplit_once(' ').unwrap();
        assert!("NESW".contains(facing));
        assert!(City::from_text(&text.replacen(line, &format!("{head} Q my house"), 1)).is_err());
    }

    #[test]
    fn version_1_saves_still_load() {
        let (city, _) = lived_in();
        let new = city.to_text();
        assert!(new.contains("\nmonth "));
        let old: String = new
            .lines()
            .filter(|l| !l.starts_with("month") && !l.starts_with("name") && !l.starts_with("land"))
            .map(|l| format!("{l}\n"))
            .collect();
        let loaded = City::from_text(&old.replacen("omarcity 10", "omarcity 1", 1)).unwrap();
        assert!(loaded.history().is_empty());
        assert!(!loaded.name().is_empty() && loaded.plot().is_none());
        assert_eq!(loaded.stats(), city.stats());
    }

    #[test]
    fn hills_are_kept_and_impossible_ones_refused() {
        let mut city = City::flat(6, 6);
        for _ in 0..2 {
            city.apply(Command::Shape(Pos::new(2, 2), (2, 2), true)).unwrap();
        }
        let text = city.to_text();
        assert_eq!(City::from_text(&text).unwrap().to_text(), text);
        assert!(text.contains("\nland 0122210\n"), "{text}");
        for wrong in ["land 0129210", "land 012221", "land 01222100", "land 012z210", "land"] {
            assert!(City::from_text(&text.replacen("land 0122210", wrong, 1)).is_err(), "{wrong}");
        }
        assert!(City::from_text(&text.replacen("land 0122210\n", "", 1)).is_err(), "a row is missing");
        // Roads may climb, but water always lies at the bottom.
        let first_column = |tile| text.replace("row ..", &format!("row {tile}"));
        assert!(City::from_text(&first_column("r.")).is_ok());
        assert!(City::from_text(&first_column("~.")).is_err());
    }

    #[test]
    fn older_town_halls_start_to_govern() {
        let mut city = City::flat(4, 4);
        let hall = |x, purpose| {
            let (recipe, origin) = ("town_hall".into(), Pos::new(x, 0));
            Command::Build(Building {
                recipe,
                origin,
                size: (2, 2),
                seed: 0,
                purpose,
                level: 2,
                facing: None,
            })
        };
        city.apply(hall(0, Use::Civic)).unwrap();
        city.apply(hall(2, Use::Culture)).unwrap();
        let text = city.to_text();
        assert_eq!(City::from_text(&text).unwrap().to_text(), text);
        let old = text.replacen(&format!("omarcity {VERSION}"), "omarcity 4", 1).replace(" U ", " V ");
        let old = old.replace(" - town_hall", " town_hall");
        assert_eq!(City::from_text(&old).unwrap().stats().offices, 2);
    }

    #[test]
    fn damaged_saves_are_refused_and_never_crash() {
        assert!(City::from_text("").is_err());
        assert!(City::from_text("omarcity 1\n").unwrap_err().contains("incomplete"));
        assert!(City::from_text("omarcity 109\n").unwrap_err().contains("newer"));
        assert!(City::from_text("omarcity 1\nsize 999999 999999\n").is_err());
        let text = lived_in().0.to_text();
        for cut in (0..text.len()).step_by(97) {
            // Cutting between two buildings still leaves a valid city, so only crashes matter.
            let _ = City::from_text(&text[..cut]);
        }
        let building = text.lines().find(|l| l.starts_with("building")).unwrap();
        assert!(City::from_text(&format!("{text}{building}\n")).is_err(), "two buildings on one lot");
        assert!(City::from_text(&text.replace("tax 7", "tax 200")).is_err());
        assert!(City::from_text(&text.replace("tax 7", "plot 3 0")).is_err());
        assert!(City::from_text(&text.replace("tax 7", "name \u{7}")).is_err());
    }
}
