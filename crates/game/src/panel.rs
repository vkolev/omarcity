//! The statistics, one page per tab: what the city needs, where the money goes, and how it developed.

use crate::canvas::{Item, TEXT, color, faded};
use crate::game::{MONTHS, money, thousands, zone_color};
use crate::toolbar::{Rect, Shelf};
use crate::window::{TABS, TITLE, Tab};
use omarcity_art::{Rgb, Style};
use omarcity_sim::{City, INTEREST, LEVEL_AT, Month, PEOPLE_PER_OFFICE, Service, Stats, Use};
use raylib::prelude::*;

/// Every page has the same size, so the window does not jump.
pub const SIZE: (i32, i32) = (344, TITLE + TABS + 410);
const PAD: i32 = 14;
const LINE: i32 = 24;
const GRAPH: i32 = 66;
/// From here on something should be done about it.
pub const TOO_JAMMED: f32 = 0.2;
pub const TOO_DIRTY: f32 = 0.3;
pub const TOO_UNSAFE: f32 = 0.35;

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

/// Where the loan is shown on the money page, below everything else.
const BANK: i32 = 356;

/// Lowers taxes on the left, or raises them on the right.
pub fn tax_button(frame: Rect, step: i32) -> Rect {
    button(frame, 10, step)
}

/// Pays back on the left, or borrows on the right.
pub fn loan_button(frame: Rect, step: i32) -> Rect {
    button(frame, BANK, step)
}

/// One of the two small buttons on the line that starts `y` below the tabs.
fn button(frame: Rect, y: i32, step: i32) -> Rect {
    let x = frame.x + PAD + 120 + if step > 0 { 30 } else { 0 };
    Rect { x, y: frame.y + TITLE + TABS + y - 2, width: 26, height: 24 }
}

pub struct Panel<'a> {
    pub city: &'a City,
    pub stats: &'a Stats,
    pub style: &'a Style,
    /// None when it is somewhere else.
    pub mouse: Option<(i32, i32)>,
    /// The tax button under the mouse.
    pub tax: Option<i32>,
    /// The loan button under the mouse.
    pub loan: Option<i32>,
    /// The whole window.
    pub frame: Rect,
}

impl Panel<'_> {
    pub fn draw(&self, rl: &RaylibHandle, tab: Tab, items: &mut Vec<Item>) {
        let y = self.frame.y + TITLE + TABS + 10;
        match tab {
            Tab::City => self.city_page(rl, items, y),
            Tab::Life => self.life_page(rl, items, y),
            Tab::Money => self.money_page(rl, items, y),
            Tab::Graphs => self.graphs_page(rl, items, y),
        }
    }

    fn city_page(&self, rl: &RaylibHandle, items: &mut Vec<Item>, mut y: i32) {
        let (interface, s) = (&self.style.interface, self.stats);
        let ink = interface.foreground;
        self.heading(items, &mut y, "Demand");
        for (label, zone, demand) in [
            ("Homes", Use::Residential, s.demand[0]),
            ("Shops", Use::Commercial, s.demand[1]),
            ("Industry", Use::Industrial, s.demand[2]),
        ] {
            self.text(items, label, self.left(), y, ink);
            // The bar grows right when more is wanted, and left when there is too much.
            let (middle, reach) = (self.right() - 80, 80.0);
            let length = (demand.abs() * reach).round() as i32;
            let x = if demand < 0.0 { middle - length } else { middle };
            let tint = color(zone_color(self.style, zone).lit(0.7));
            items.push(Item::Fill { x, y: y + 5, width: length, height: 10, color: tint });
            let tint = color(interface.muted);
            items.push(Item::Fill { x: middle, y: y + 1, width: 2, height: 18, color: tint });
            y += LINE;
        }
        y += 6;
        self.heading(items, &mut y, "People reached");
        for (i, name) in ["Fire", "Police", "School", "Health"].into_iter().enumerate() {
            let needed = s.residents >= Service::ALL[i].needed_at();
            let tint = match s.coverage[i] {
                c if needed && c < 0.6 => interface.warning,
                _ if needed => ink,
                _ => interface.muted,
            };
            self.text(items, name, self.left(), y, tint);
            let value = match (needed, s.coverage[i] > 0.0) {
                // Nobody misses it yet.
                (false, false) => format!("from {} people", thousands(Service::ALL[i].needed_at())),
                _ => format!("{:.0}%", s.coverage[i] * 100.0),
            };
            self.text(items, &value, self.right() - rl.measure_text(&value, TEXT), y, tint);
            y += LINE;
        }
        y += 6;
        self.row(rl, items, &mut y, "Visitors", &thousands(s.visitors), ink);
        if let Some((goal, _)) = GOALS.iter().find(|(goal, _)| *goal > s.residents) {
            self.row(rl, items, &mut y, "Next goal", &format!("{} people", thousands(*goal)), ink);
            let width = self.right() - self.left();
            let done = (width as i64 * s.residents / goal) as i32;
            let bar = |width, tint| Item::Fill { x: self.left(), y, width, height: 6, color: tint };
            items.push(bar(width, faded(interface.muted, 110)));
            items.push(bar(done, color(interface.accent)));
        }
    }

    /// What people live with. The bars say how much, and red ones that something should be done.
    fn life_page(&self, rl: &RaylibHandle, items: &mut Vec<Item>, mut y: i32) {
        let (interface, s) = (&self.style.interface, self.stats);
        for (label, value, is_bad) in [
            ("Trips in jams", s.jammed, s.jammed > TOO_JAMMED),
            ("Pollution", s.pollution, s.pollution > TOO_DIRTY),
            ("Crime", s.crime, s.crime > TOO_UNSAFE),
            ("Land value", s.land_value, false),
        ] {
            let ink = if is_bad { interface.warning } else { interface.foreground };
            self.row(rl, items, &mut y, label, &format!("{:.0}%", value * 100.0), ink);
            let width = self.right() - self.left();
            let bar = |width, tint| Item::Fill { x: self.left(), y, width, height: 6, color: tint };
            items.push(bar(width, faded(interface.muted, 110)));
            let tint = if is_bad { interface.warning } else { interface.accent };
            items.push(bar((width as f32 * value.clamp(0.0, 1.0)) as i32, color(tint)));
            y += 20;
        }
        let fires = self.city.fires().len();
        let ink = if fires > 0 { interface.warning } else { interface.foreground };
        self.row(rl, items, &mut y, "Burning now", &fires.to_string(), ink);
        y += 6;
        for line in ["Dear land pays more tax.", "Press o to see all this", "on the map."] {
            self.text(items, line, self.left(), y, interface.muted);
            y += LINE;
        }
    }

    fn money_page(&self, rl: &RaylibHandle, items: &mut Vec<Item>, mut y: i32) {
        let (interface, s) = (&self.style.interface, self.stats);
        let (ink, tax) = (interface.foreground, self.city.tax());
        self.buttons(rl, items, tax_button, self.tax);
        let signed = |amount: i64| format!("{}{}", if amount > 0 { "+" } else { "" }, thousands(amount));
        self.row(rl, items, &mut y, &format!("Taxes {tax}%"), &signed(s.income), ink);
        let tint = if tax > s.fair_tax { interface.warning } else { interface.muted };
        self.text(items, &format!("People accept {}%", s.fair_tax), self.left(), y, tint);
        y += LINE + 6;

        self.row(rl, items, &mut y, "Trade", &signed(s.trade), ink);
        self.row(rl, items, &mut y, "Roads", &signed(-s.road_upkeep), ink);
        self.row(rl, items, &mut y, "Theft", &signed(-s.stolen), ink);
        self.row(rl, items, &mut y, "Loan", &signed(-s.loan), ink);
        for shelf in [Shelf::Services, Shelf::Government, Shelf::Culture, Shelf::Landmarks, Shelf::Parks] {
            let theirs = self.city.buildings().filter(|b| Shelf::of(b.purpose) == shelf);
            let cost: i64 = theirs.map(|b| b.upkeep()).sum();
            self.row(rl, items, &mut y, shelf.name(), &signed(-cost), ink);
        }
        let line = Item::Fill {
            x: self.left(),
            y: y + 1,
            width: self.right() - self.left(),
            height: 1,
            color: faded(interface.muted, 160),
        };
        items.push(line);
        y += 7;
        let balance = s.balance();
        let tint = if balance < 0 { interface.warning } else { interface.accent };
        self.row(rl, items, &mut y, "Each month", &signed(balance), tint);
        let tint = if self.city.funds() < 0 { interface.warning } else { ink };
        self.row(rl, items, &mut y, "In the bank", &money(self.city.funds()), tint);

        let mut y = self.frame.y + TITLE + TABS + BANK;
        self.buttons(rl, items, loan_button, self.loan);
        let owed = self.city.loan().map_or(0, |loan| loan.owed);
        self.row(rl, items, &mut y, "Owed", &money(owed), ink);
        let more = (self.city.loan_limit(s) - owed).max(0);
        let terms = format!("Lends {} more, {INTEREST}% a year", money(more));
        self.text(items, &terms, self.left(), y, interface.muted);
    }

    /// Two small buttons, the one under the mouse lighter.
    fn buttons(
        &self,
        rl: &RaylibHandle,
        items: &mut Vec<Item>,
        place: fn(Rect, i32) -> Rect,
        pointed: Option<i32>,
    ) {
        let interface = &self.style.interface;
        for (step, sign) in [(-1, "-"), (1, "+")] {
            let r = place(self.frame, step);
            let shade = if pointed == Some(step) { 130 } else { 60 };
            let (x, y, width, height) = (r.x, r.y, r.width, r.height);
            items.push(Item::Fill { x, y, width, height, color: faded(interface.muted, shade) });
            let x = x + (width - rl.measure_text(sign, TEXT)) / 2;
            self.text(items, sign, x, y + 2, interface.foreground);
        }
    }

    fn graphs_page(&self, rl: &RaylibHandle, items: &mut Vec<Item>, mut y: i32) {
        let s = self.stats;
        let shade = |zone| zone_color(self.style, zone).lit(0.7);
        let (homes, industry) = (shade(Use::Residential), shade(Use::Industrial));
        self.graph(rl, items, &mut y, "People", s.residents, thousands, |m| m.residents, homes);
        let jobs = s.shop_jobs + s.factory_jobs;
        self.graph(rl, items, &mut y, "Jobs", jobs, thousands, |m| m.jobs, industry);
        let ink = self.style.interface.foreground.lit(0.7);
        self.graph(rl, items, &mut y, "Money", self.city.funds(), money, |m| m.funds, ink);
    }

    fn left(&self) -> i32 {
        self.frame.x + PAD
    }

    fn right(&self) -> i32 {
        self.frame.x + self.frame.width - PAD
    }

    fn text(&self, items: &mut Vec<Item>, text: &str, x: i32, y: i32, tint: Rgb) {
        items.push(Item::Text { text: text.into(), x, y, color: color(tint) });
    }

    fn heading(&self, items: &mut Vec<Item>, y: &mut i32, text: &str) {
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
        self.text(items, value, self.right() - rl.measure_text(value, TEXT), *y, tint);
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
        let (left, width) = (self.left(), self.right() - self.left());
        let (months, step) = visible(self.city.history(), width);
        let top = *y + LINE;
        let on_graph = |(x, y): &(i32, i32)| (top - LINE..top + GRAPH).contains(y) && *x >= left;
        let pointed = self
            .mouse
            .filter(on_graph)
            .map(|(x, _)| ((x - left) / step) as usize)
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
