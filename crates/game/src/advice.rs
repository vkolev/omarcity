//! What the city needs next, in one sentence.

use crate::game::service_name;
use crate::panel::{TOO_DIRTY, TOO_JAMMED, TOO_UNSAFE};
use omarcity_sim::{City, Disaster, DisasterKind, Fire, LEVEL_AT, PEOPLE_PER_OFFICE, Service, Stats};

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
    if city.funds() < 0 {
        return Some(("You are in debt and cannot build. Raise taxes with ]".into(), true));
    }
    let unreached = |f: &&Fire| !city.is_served(f.at, Service::Fire);
    if city.fires().iter().any(|f| unreached(&f)) {
        return Some((
            "A fire burns where no fire station reaches. Press e to see it, 4 to build one".into(),
            true,
        ));
    }
    if balance < 0 && s.residents > 0 {
        return Some(("You are losing money. Grow the city, or raise taxes with ]".into(), true));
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
    if city.tax() > s.fair_tax && homes.max(shops).max(industry) < 0.05 {
        let useful = s.offices < (s.residents / PEOPLE_PER_OFFICE).min(3);
        let way_out = if useful { ", or 8 to add government" } else { "" };
        return Some((format!("Taxes over {}% are too high. Press [{way_out}", s.fair_tax), true));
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
            false => (format!("{name} is next door. Drag a road to the {edge} edge"), false),
            true => (format!("{name} needs a road to you. Press m to go there"), false),
        });
    }
    None
}
