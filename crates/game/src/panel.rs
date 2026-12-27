//! The statistics panel: how the city develops, where the money goes, and what it needs next.

use crate::canvas::{Item, TEXT, color, faded};
use crate::game::{MONTHS, money, service_name, thousands, wrap, zone_color};
use omarcity_art::{Rgb, Style};
use omarcity_sim::{City, LEVEL_AT, Month, PEOPLE_PER_OFFICE, Service, Stats, Use};
use raylib::prelude::*;

pub const WIDTH: i32 = 300;
const PAD: i32 = 14;
const LINE: i32 = 24;
const GRAPH: i32 = 38;

/// Population goals, and what reaching them means.
pub const GOALS: [(i64, &str); 11] = [
    (50, "A village is born"),
    (LEVEL_AT[1], "Apartments, offices and factories can now be built"),
    (300, "People now expect a fire station"),
    (500, "People now expect police"),
    (700, "People now expect a school"),
    (LEVEL_AT[2], "Towers and skyscrapers can now be built"),
    (PEOPLE_PER_OFFICE, "A government building now lets people accept higher taxes"),
    (1_500, "People now expect a hospital"),
    (2_500, "A city. Press m to start another one next door"),
    (5_000, "A big city"),
    (10_000, "A metropolis"),
];

pub struct Panel<'a> {
    pub city: &'a City,
    pub stats: &'a Stats,
    pub style: &'a Style,
    pub mouse: (i32, i32),
    /// Top right corner.
    pub right: i32,
    pub top: i32,
}

impl Panel<'_> {
    /// Draws the panel and returns its height.
    pub fn draw(&self, rl: &RaylibHandle, items: &mut Vec<Item>) -> i32 {
        let interface = &self.style.interface;
        let ink = interface.foreground;
        let shade = |zone| zone_color(self.style, zone).lit(0.7);
        let frame = items.len();
        items.push(Item::Fill { x: 0, y: 0, width: 0, height: 0, color: Color::BLANK });
        let mut y = self.top + 10;

        let s = self.stats;
        let jobs = s.shop_jobs + s.factory_jobs;
        self.graph(
            rl,
            items,
            &mut y,
            "People",
            s.residents,
            thousands,
            |m| m.residents,
            shade(Use::Residential),
        );
        self.graph(rl, items, &mut y, "Jobs", jobs, thousands, |m| m.jobs, shade(Use::Industrial));
        let funds = self.city.funds();
        self.graph(rl, items, &mut y, "Money", funds, money, |m| m.funds, ink.lit(0.7));

        self.heading(items, &mut y, "Each month");
        let balance = s.balance();
        for (label, amount) in [
            (format!("Taxes {}%", self.city.tax()), s.income),
            ("Trade".into(), s.trade),
            ("Roads".into(), -s.road_upkeep),
            ("Public buildings".into(), -s.public_upkeep),
            ("Result".into(), balance),
        ] {
            if label == "Trade" && !s.linked.contains(&true) {
                continue;
            }
            let tint = if label == "Result" && amount < 0 { interface.warning } else { ink };
            let sign = if amount > 0 { "+" } else { "" };
            self.row(rl, items, &mut y, &label, &format!("{sign}{}", thousands(amount)), tint);
        }

        self.heading(items, &mut y, "Demand");
        for (label, zone, demand) in [
            ("Homes", Use::Residential, s.demand[0]),
            ("Shops", Use::Commercial, s.demand[1]),
            ("Industry", Use::Industrial, s.demand[2]),
        ] {
            self.text(items, label, self.left(), y, ink);
            // The bar grows right when more is wanted, and left when there is too much.
            let (middle, reach) = (self.right - PAD - 80, 80.0);
            let length = (demand.abs() * reach).round() as i32;
            let x = if demand < 0.0 { middle - length } else { middle };
            items.push(Item::Fill { x, y: y + 5, width: length, height: 10, color: color(shade(zone)) });
            items.push(Item::Fill {
                x: middle,
                y: y + 1,
                width: 2,
                height: 18,
                color: color(interface.muted),
            });
            y += LINE;
        }

        if s.visitors > 0 {
            self.row(rl, items, &mut y, "Visitors", &thousands(s.visitors), ink);
        }

        // Two by two, once the city needs them or has them.
        let relevant = |i: usize| s.residents >= Service::ALL[i].needed_at() || s.coverage[i] > 0.0;
        if (0..4).any(relevant) {
            self.heading(items, &mut y, "People reached");
            for (i, name) in ["Fire", "Police", "School", "Health"].into_iter().enumerate() {
                let x = self.left() + (i as i32 % 2) * (WIDTH / 2);
                let needed = s.residents >= Service::ALL[i].needed_at();
                let tint = match s.coverage[i] {
                    c if needed && c < 0.6 => interface.warning,
                    _ if needed => ink,
                    _ => interface.muted,
                };
                self.text(items, &format!("{name} {:.0}%", s.coverage[i] * 100.0), x, y, tint);
                y += LINE * (i as i32 % 2);
            }
        }

        if let Some((goal, _)) = GOALS.iter().find(|(goal, _)| *goal > s.residents) {
            y += 8;
            self.row(rl, items, &mut y, "Next goal", &format!("{} people", thousands(*goal)), ink);
            let width = WIDTH - 2 * PAD;
            let done = (width as i64 * s.residents / goal) as i32;
            let bar = |width, tint| Item::Fill { x: self.left(), y, width, height: 6, color: tint };
            items.push(bar(width, faded(interface.muted, 110)));
            items.push(bar(done, color(interface.accent)));
            y += 14;
        }

        y += 6;
        let (need, urgent) = self.need();
        for line in wrap(&need, (WIDTH - 2 * PAD) as usize / 12) {
            self.text(
                items,
                &line,
                self.left(),
                y,
                if urgent { interface.warning } else { interface.accent },
            );
            y += LINE;
        }
        let height = y - self.top + 6;
        items[frame] = Item::Fill {
            x: self.right - WIDTH,
            y: self.top,
            width: WIDTH,
            height,
            color: faded(interface.background, 235),
        };
        height
    }

    fn left(&self) -> i32 {
        self.right - WIDTH + PAD
    }

    fn text(&self, items: &mut Vec<Item>, text: &str, x: i32, y: i32, tint: Rgb) {
        items.push(Item::Text { text: text.into(), x, y, color: color(tint) });
    }

    fn heading(&self, items: &mut Vec<Item>, y: &mut i32, text: &str) {
        *y += 6;
        self.text(items, text, self.left(), *y, self.style.interface.muted);
        *y += LINE;
    }

    fn row(
        &self,
        rl: &RaylibHandle,
        items: &mut Vec<Item>,
        y: &mut i32,
        label: &str,
        value: &str,
        tint: Rgb,
    ) {
        self.text(items, label, self.left(), *y, self.style.interface.foreground);
        self.text(items, value, self.right - PAD - rl.measure_text(value, TEXT), *y, tint);
        *y += LINE;
    }

    /// One measure over time. Pointing at a month shows its value instead of today's.
    #[allow(clippy::too_many_arguments)]
    fn graph(
        &self,
        rl: &RaylibHandle,
        items: &mut Vec<Item>,
        y: &mut i32,
        label: &str,
        now: i64,
        show: fn(i64) -> String,
        pick: fn(&Month) -> i64,
        tint: Rgb,
    ) {
        let interface = &self.style.interface;
        let (left, width) = (self.left(), WIDTH - 2 * PAD);
        let (months, step) = visible(self.city.history(), width);
        let top = *y + LINE;
        let pointed = (self.mouse.1 >= *y && self.mouse.1 < top + GRAPH && self.mouse.0 >= left)
            .then(|| ((self.mouse.0 - left) / step) as usize)
            .filter(|i| *i < months.len());

        let (name, value) = match pointed {
            Some(i) => {
                let month = self.city.day() / 30 - (months.len() - i) as u32;
                let date = format!("{}, year {}", MONTHS[(month % 12) as usize], month / 12 + 1);
                (date, show(pick(&months[i])))
            }
            None => (label.into(), show(now)),
        };
        self.row(rl, items, y, &name, &value, interface.foreground);

        let values: Vec<i64> = months.iter().map(pick).collect();
        for (i, (from, height)) in bars(&values, GRAPH).into_iter().enumerate() {
            let tint = if pointed == Some(i) { interface.accent } else { tint };
            let x = left + i as i32 * step;
            // A gap between bars, once they are wide enough to have one.
            let width = if step > 4 { step - 1 } else { step };
            items.push(Item::Fill { x, y: top + from, width, height, color: color(tint) });
        }
        let floor =
            Item::Fill { x: left, y: top + GRAPH, width, height: 1, color: faded(interface.muted, 160) };
        items.push(floor);
        *y = top + GRAPH + 8;
    }

    /// The most useful thing to do now, and whether it is a problem.
    fn need(&self) -> (String, bool) {
        let s = self.stats;
        let [homes, shops, industry] = s.demand;
        let balance = s.balance();
        if self.city.funds() < 0 {
            return ("You are in debt and cannot build. Raise taxes with ]".into(), true);
        }
        if balance < 0 && s.residents > 0 {
            return ("You are losing money. Grow the city, or raise taxes with ]".into(), true);
        }
        let lacking =
            |s: &Service| self.stats.residents >= s.needed_at() && self.stats.coverage[*s as usize] < 0.6;
        if let Some(service) = Service::ALL.into_iter().find(lacking) {
            let key = service as usize + 4;
            return (format!("Too few people have {} nearby. Press {key}", service_name(service)), true);
        }
        // Only ask for land when what is zoned is nearly used up.
        let wanted = [
            (homes, s.vacant[0], "People want to move in. Zone more homes with 1"),
            (shops, s.vacant[1], "People want to shop. Zone more shops with 2"),
            (industry, s.vacant[2], "Companies want land. Zone more industry with 3"),
        ];
        let most = wanted.into_iter().filter(|(d, free, _)| *d > 0.1 && *free < 6);
        if let Some((.., advice)) = most.max_by(|a, b| a.0.total_cmp(&b.0)) {
            return (advice.into(), false);
        }
        // Too high for everybody, so more land or jobs would not help.
        if self.city.tax() > s.fair_tax && homes.max(shops).max(industry) < 0.05 {
            let useful = s.offices < (s.residents / PEOPLE_PER_OFFICE).min(3);
            let way_out = if useful { ", or 8 to add government" } else { "" };
            return (format!("Taxes over {}% are too high. Press [{way_out}", s.fair_tax), true);
        }
        if s.residents >= LEVEL_AT[2] && s.visitors < s.residents / 16 && shops < 0.1 {
            return ("Shops need customers. Press 9 and build culture".into(), false);
        }
        if homes < -0.1 {
            return ("There are not enough jobs. Zone shops or industry".into(), true);
        }
        if s.residents == 0 {
            return ("Nobody lives here yet".into(), false);
        }
        for side in 0..4 {
            let Some(n) = self.city.neighbour(side).filter(|_| !s.linked[side]) else { continue };
            let edge = ["top right", "bottom right", "bottom left", "top left"][side];
            let name = &n.name;
            return match s.exits[side] {
                false => (format!("{name} is next door. Drag a road to the {edge} edge"), false),
                true => (format!("{name} needs a road to you. Press m to go there"), false),
            };
        }
        ("The city is growing by itself".into(), false)
    }
}

/// The months that fit, newest last, and how many pixels each one gets.
fn visible(history: &[Month], width: i32) -> (&[Month], i32) {
    const NARROWEST: i32 = 3;
    let fits = (width / NARROWEST) as usize;
    let shown = &history[history.len().saturating_sub(fits)..];
    (shown, (width / shown.len().max(1) as i32).clamp(NARROWEST, 12))
}

/// Offset from the top and height of each bar. Zero is always part of the scale, so bars are honest.
fn bars(values: &[i64], height: i32) -> Vec<(i32, i32)> {
    let highest = values.iter().copied().max().unwrap_or(0).max(0);
    let lowest = values.iter().copied().min().unwrap_or(0).min(0);
    if highest == lowest {
        return vec![(height, 0); values.len()];
    }
    let range = (highest - lowest) as f64;
    let at = |v: i64| ((highest - v) as f64 / range * height as f64).round() as i32;
    let zero = at(0);
    values.iter().map(|&v| (at(v).min(zero), (at(v) - zero).abs())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_start_at_zero_and_debts_hang_below_it() {
        assert_eq!(bars(&[10, 20, 0], 40), [(20, 20), (0, 40), (40, 0)]);
        assert_eq!(bars(&[10, -10], 40), [(0, 20), (20, 20)]);
        assert_eq!(bars(&[0, 0], 40).iter().map(|b| b.1).sum::<i32>(), 0);
        assert!(bars(&[], 40).is_empty());
    }

    #[test]
    fn long_histories_show_the_newest_months() {
        let history: Vec<Month> = (0..500).map(|n| Month { residents: n, jobs: 0, funds: 0 }).collect();
        let (shown, step) = visible(&history, 272);
        assert_eq!((shown.len(), shown.last().unwrap().residents, step), (90, 499, 3));
        assert_eq!(visible(&history[..4], 272).1, 12);
        assert!(visible(&[], 272).0.is_empty());
    }
}
