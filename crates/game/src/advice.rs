//! What the city needs next, in one sentence.

use crate::game::{money, service_name, thousands};
use crate::panel::{TOO_DIRTY, TOO_JAMMED, TOO_UNSAFE};
use omarcity_sim::{City, Disaster, DisasterKind, Fire, LEVEL_AT, PEOPLE_PER_OFFICE, Service, Stats, Use};

/// What a disaster does, or will do, and what helps against it.
fn trouble(d: &Disaster) -> String {
    if !d.is_raging() {
        let what = match d.kind {
            DisasterKind::Drought => "Drought in DAYS. Fires will spread. Press 4 for fire stations",
            DisasterKind::Flood => "Flood in DAYS. Press e to look. Land raised with h stays dry",
            DisasterKind::Tornado => "Tornado in DAYS. Have money ready to rebuild roads",
        };
        return what.replace("DAYS", &format!("{} days", -d.days));
    }
    let left = d.kind.length() - d.days;
    match d.kind {
        DisasterKind::Drought => {
            format!("Drought for {left} more days. Fires spread where no station reaches")
        }
        DisasterKind::Flood => format!("Flood! The water is gone in {left} days. Press e to look"),
        DisasterKind::Tornado => "A tornado crosses the city. Press e to follow it".into(),
    }
}

/// Why taxes are too high, and the way out.
fn taxes_too_high(s: &Stats) -> String {
    let useful = s.offices < (s.residents / PEOPLE_PER_OFFICE).min(3);
    let way_out = if useful { ", or 8 to add government" } else { "" };
    format!("Taxes over {}% drive people away. Press [{way_out}", s.fair_tax)
}

/// Where the money goes when the city spends more than it earns. Higher taxes are never the answer past
/// what people accept: the city shrinks and earns even less. Vlad's second city went into debt that way.
fn spending(city: &City, s: &Stats) -> String {
    if city.tax() < s.fair_tax {
        return format!("Raise taxes up to {}% with ]", s.fair_tax);
    }
    let stations: Vec<i64> =
        city.buildings().filter(|b| matches!(b.purpose, Use::Service(_))).map(|b| b.upkeep()).collect();
    let (count, stations) = (stations.len(), stations.iter().sum::<i64>());
    let others = s.public_upkeep - stations;
    let people = thousands(s.residents);
    if s.loan > stations.max(s.road_upkeep).max(others) {
        format!("The loan costs {} a month until it is paid back. The city grows into it", money(s.loan))
    } else if stations >= s.road_upkeep && stations >= others {
        let what = if count == 1 { "1 station costs".into() } else { format!("{count} stations cost") };
        format!("{what} {} a month, more than {people} people pay. The city grows into them", money(stations))
    } else if s.road_upkeep >= others {
        format!("Roads cost {} a month. Bulldoze those that lead nowhere", money(s.road_upkeep))
    } else {
        format!("Parks, government and culture cost {} a month, more than {people} people pay", money(others))
    }
}

/// The most useful thing to do now, and whether it is a problem.
pub fn need(city: &City, s: &Stats) -> Option<(String, bool)> {
    if let Some(d) = city.disaster() {
        return Some((trouble(d), true));
    }
    let broken = city.broken_roads().count();
    if broken > 0 {
        let roads = if broken == 1 { "1 road tile is".into() } else { format!("{broken} road tiles are") };
        return Some((format!("{roads} broken. Press e to look, r to rebuild for half the price"), true));
    }
    let [homes, shops, industry] = s.demand;
    let balance = s.balance();
    let too_high = city.tax() > s.fair_tax;
    if city.funds() < 0 {
        let way_out = if too_high { taxes_too_high(s) } else { spending(city, s) };
        let bank = if city.may_borrow() > 0 { "Press } to borrow from the bank. " } else { "" };
        return Some((format!("In debt, nothing can be built. {bank}{way_out}"), true));
    }
    let unreached = |f: &&Fire| !city.is_served(f.at, Service::Fire);
    if city.fires().iter().any(|f| unreached(&f)) {
        return Some((
            "A fire burns where no fire station reaches. Press e to see it, 4 to build one".into(),
            true,
        ));
    }
    if balance < 0 && s.residents > 0 {
        let way_out = if too_high { taxes_too_high(s) } else { spending(city, s) };
        return Some((format!("Losing {} a month. {way_out}", money(-balance)), true));
    }
    let lacking = |n: &Service| s.residents >= n.needed_at() && s.coverage[*n as usize] < 0.6;
    if let Some(service) = Service::ALL.into_iter().find(lacking) {
        let key = service as usize + 4;
        return Some((format!("Too few people have {} nearby. Press {key}", service_name(service)), true));
    }
    // What people suffer from comes before more of them.
    if s.jammed > TOO_JAMMED {
        return Some((
            "Roads are jammed. Press o, then r twice and drag an avenue over the red ones".into(),
            true,
        ));
    }
    if s.pollution > TOO_DIRTY {
        return Some((
            "Homes lie in smoke. Press o. Keep industry away, or plant trees between".into(),
            true,
        ));
    }
    if s.crime > TOO_UNSAFE {
        return Some(("Crime is high. Press o to see where, and 5 to build police there".into(), true));
    }
    // Only ask for land when what is zoned is nearly used up.
    let wanted = [
        (homes, s.vacant[0], "People want to move in. Zone more homes with 1"),
        (shops, s.vacant[1], "People want to shop. Zone more shops with 2"),
        (industry, s.vacant[2], "Companies want land. Zone more industry with 3"),
    ];
    let most = wanted.into_iter().filter(|(d, free, _)| *d > 0.1 && *free < 6);
    if let Some((.., advice)) = most.max_by(|a, b| a.0.total_cmp(&b.0)) {
        return Some((advice.into(), false));
    }
    // Too high for everybody, so more land or jobs would not help.
    if too_high && homes.max(shops).max(industry) < 0.05 {
        return Some((taxes_too_high(s), true));
    }
    if s.residents >= LEVEL_AT[2] && s.visitors < s.residents / 16 && shops < 0.1 {
        return Some(("Shops need customers. Press 9 and build culture".into(), false));
    }
    if homes < -0.1 {
        return Some(("There are not enough jobs. Zone shops or industry".into(), true));
    }
    if s.residents == 0 {
        return None;
    }
    for side in 0..4 {
        let Some(n) = city.neighbour(side).filter(|_| !s.linked[side]) else { continue };
        let edge = ["top right", "bottom right", "bottom left", "top left"][side];
        let name = &n.name;
        return Some(match s.exits[side] {
            false => (format!("{name} is next door. Drag a road to the sign at the {edge} edge"), false),
            true => (format!("{name} needs a road to its sign. Press m to go there"), false),
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use omarcity_sim::{Building, Command, Pos, Road};

    /// A street of small homes with two of every early station across it: more than its people pay for.
    fn costly_town(tax: u8) -> City {
        let mut city = City::flat(40, 12);
        city.set_funds(100_000);
        for x in 0..40 {
            city.apply(Command::Road(Road::Street, Pos::new(x, 5))).unwrap();
        }
        let mut put = |x: i32, y: i32, purpose: Use| {
            let building = Building {
                recipe: "s".into(),
                origin: Pos::new(x, y),
                size: (2, 2),
                seed: 0,
                purpose,
                level: 1,
                facing: None,
            };
            city.apply(Command::Build(building)).unwrap();
        };
        for x in (0..36).step_by(2) {
            put(x, 6, Use::Residential);
        }
        for (i, service) in [Service::Fire, Service::Police, Service::School].into_iter().enumerate() {
            put(i as i32 * 4, 3, Use::Service(service));
            put(i as i32 * 4 + 2, 3, Use::Service(service));
        }
        city.set_tax(tax);
        city.refresh();
        city
    }

    fn advice(city: &City) -> String {
        need(city, &city.stats()).unwrap().0
    }

    #[test]
    fn losing_money_is_never_answered_with_taxes_people_do_not_accept() {
        let fair = costly_town(7);
        assert!(fair.stats().balance() < 0, "{:?}", fair.stats());
        let said = advice(&fair);
        assert!(said.contains("6 stations") && !said.contains(']'), "{said}");

        let high = costly_town(12);
        let said = advice(&high);
        assert!(said.contains("over 7%") && said.contains('[') && !said.contains(']'), "{said}");

        let low = costly_town(4);
        assert!(advice(&low).contains("up to 7%"), "{}", advice(&low));
    }

    #[test]
    fn debt_names_the_way_out() {
        for (tax, expected) in [(12, "over 7%"), (7, "stations")] {
            let mut city = costly_town(tax);
            city.set_funds(-500);
            let said = advice(&city);
            assert!(said.starts_with("In debt") && said.contains(expected) && !said.contains(']'), "{said}");
            assert!(said.contains("borrow"), "{said}");
            city.apply(Command::Borrow(city.may_borrow())).unwrap();
            city.set_funds(-500);
            assert!(!advice(&city).contains("borrow"), "the bank lends no more");
        }
    }
}
