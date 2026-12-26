//! Cities as text. Saves may be old, damaged or edited by hand, so loading trusts nothing.

use crate::growth::{LONGEST_HISTORY, Month};
use crate::{Building, City, Cover, Ground, HIGHEST_TAX, Pos, Use, footprint};
use std::fmt::Write;

/// Raise this when the format changes, and keep reading every older one.
///
/// 2: monthly history.
const VERSION: u32 = 2;
const LARGEST_MAP: i32 = 1024;

fn use_letter(purpose: Use) -> char {
    match purpose {
        Use::Residential => 'R',
        Use::Commercial => 'C',
        Use::Industrial => 'I',
        Use::Civic => 'V',
    }
}

fn letter_use(letter: char) -> Option<Use> {
    [Use::Residential, Use::Commercial, Use::Industrial, Use::Civic]
        .into_iter()
        .find(|u| use_letter(*u) == letter)
}

impl City {
    pub fn to_text(&self) -> String {
        let mut out = format!(
            "omarcity {VERSION}\nsize {} {}\nday {}\nfunds {}\ntax {}\ndice {}\n",
            self.width, self.height, self.day, self.funds, self.tax, self.dice
        );
        for m in &self.history {
            writeln!(out, "month {} {} {}", m.residents, m.jobs, m.funds).expect("writing to a string");
        }
        // Two letters per tile: land and what covers it, then the zone.
        for row in self.tiles.chunks(self.width as usize) {
            out.push_str("row ");
            for tile in row {
                out.push(match (tile.ground, tile.cover) {
                    (Ground::Grass, Cover::Road) => 'r',
                    (Ground::Water, Cover::Road) => 'b',
                    (Ground::Grass, Cover::Trees) => 't',
                    (Ground::Grass, _) => '.',
                    (Ground::Water, _) => '~',
                });
                out.push(tile.zone.map_or('.', use_letter));
            }
            out.push('\n');
        }
        for b in self.buildings() {
            let (o, s, letter) = (b.origin, b.size, use_letter(b.purpose));
            // The recipe comes last, because its name may contain spaces.
            writeln!(
                out,
                "building {} {} {} {} {letter} {} {} {}",
                o.x, o.y, s.0, s.1, b.level, b.seed, b.recipe
            )
            .expect("writing to a string cannot fail");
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
        let mut rows = 0;
        for (number, line) in lines {
            let bad = || format!("line {} is damaged", number + 1);
            let (word, rest) = line.split_once(' ').ok_or_else(bad)?;
            if word == "size" {
                let (w, h) = rest.split_once(' ').ok_or_else(bad)?;
                let side = |v: &str| v.parse().ok().filter(|n| (1..=LARGEST_MAP).contains(n));
                city = Some(City::flat(side(w).ok_or_else(bad)?, side(h).ok_or_else(bad)?));
                rows = 0;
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
                            'r' => (Ground::Grass, Cover::Road),
                            'b' => (Ground::Water, Cover::Road),
                            't' => (Ground::Grass, Cover::Trees),
                            '.' => (Ground::Grass, Cover::Empty),
                            '~' => (Ground::Water, Cover::Empty),
                            _ => return Err(bad()),
                        };
                        tile.zone = match pair[1] {
                            '.' => None,
                            letter => Some(letter_use(letter).ok_or_else(bad)?),
                        };
                    }
                    rows += 1;
                }
                "building" => {
                    let building = parse_building(rest).ok_or_else(bad)?;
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
        city.filter(|c| rows == c.height).ok_or_else(|| "the file is incomplete".into())
    }
}

fn parse_building(text: &str) -> Option<Building> {
    let mut parts = text.splitn(8, ' ');
    let mut number = || parts.next()?.parse::<i32>().ok().filter(|n| (0..=LARGEST_MAP).contains(n));
    let (x, y, w, h) = (number()?, number()?, number()?, number()?);
    let mut letters = parts.next()?.chars();
    let purpose = letter_use(letters.next()?).filter(|_| letters.next().is_none())?;
    let level = parts.next()?.parse().ok().filter(|l| (1..=3).contains(l))?;
    let seed = parts.next()?.parse().ok()?;
    let recipe = parts.next().filter(|r| !r.is_empty())?.to_string();
    let good_size = (1..=16).contains(&w) && (1..=16).contains(&h);
    good_size.then_some(Building { recipe, origin: Pos::new(x, y), size: (w, h), seed, purpose, level })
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
            let _ = city.apply(if p.y % 4 == 0 { Command::Road(p) } else { Command::Zone(p, zone) });
        }
        let design = |purpose, size| Design { recipe: "my house".into(), purpose, size, level: 1 };
        let designs = vec![design(Use::Residential, (2, 1)), design(Use::Industrial, (1, 1))];
        (0..400).for_each(|_| drop(city.tick(&designs)));
        assert!(city.building_count() > 20);
        (city, designs)
    }

    #[test]
    fn a_loaded_city_is_the_same_and_continues_the_same() {
        let (mut city, designs) = lived_in();
        let mut loaded = City::from_text(&city.to_text()).unwrap();
        assert_eq!(loaded.to_text(), city.to_text());
        for _ in 0..200 {
            city.tick(&designs);
            loaded.tick(&designs);
        }
        assert_eq!(loaded.stats(), city.stats());
        assert_eq!(loaded.funds(), city.funds());
    }

    #[test]
    fn version_1_saves_still_load() {
        let (city, _) = lived_in();
        let new = city.to_text();
        assert!(new.contains("\nmonth "));
        let old: String = new.lines().filter(|l| !l.starts_with("month")).map(|l| format!("{l}\n")).collect();
        let loaded = City::from_text(&old.replacen("omarcity 2", "omarcity 1", 1)).unwrap();
        assert!(loaded.history().is_empty());
        assert_eq!(loaded.stats(), city.stats());
    }

    #[test]
    fn damaged_saves_are_refused_and_never_crash() {
        assert!(City::from_text("").is_err());
        assert!(City::from_text("omarcity 1\n").unwrap_err().contains("incomplete"));
        assert!(City::from_text("omarcity 99\n").unwrap_err().contains("newer"));
        assert!(City::from_text("omarcity 1\nsize 999999 999999\n").is_err());
        let text = lived_in().0.to_text();
        for cut in (0..text.len()).step_by(97) {
            // Cutting between two buildings still leaves a valid city, so only crashes matter.
            let _ = City::from_text(&text[..cut]);
        }
        let building = text.lines().find(|l| l.starts_with("building")).unwrap();
        assert!(City::from_text(&format!("{text}{building}\n")).is_err(), "two buildings on one lot");
        assert!(City::from_text(&text.replace("tax 7", "tax 200")).is_err());
    }
}
