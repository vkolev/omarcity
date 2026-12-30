//! The buttons and windows: what is open, what a click does, and how they are drawn.

use super::*;
use crate::panel::{self, Panel};
use crate::toolbar::{self, Button, Rect, Shelf};
use crate::window::{Kind, TITLE, Tab, Window, body, close_button};
use omarcity_art::{Interface, RoadTile, Slope};
use omarcity_sim::{APPEAL_FOR, EAST, FAME_REACH, LEVEL_AT, PEOPLE_PER_OFFICE, WEST};

/// Rows of the window for choosing a building.
const SHELF: i32 = 460;
const ROW: i32 = 112;
/// Width of the picture of a building.
const PICTURE: i32 = 140;
/// The window about one building.
const ABOUT: (i32, i32) = (430, TITLE + ROW + 66);

/// The part of a window that a click hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit {
    Title,
    Close,
    /// Counted from the first row on view.
    Row(usize),
    Tab(Tab),
    /// Raises or lowers taxes.
    Tax(i32),
    /// Borrows from the bank, or pays back.
    Loan(i32),
    /// Nothing that can be clicked.
    Body,
}

/// Where row `n` of a list is.
fn row(frame: Rect, n: usize) -> Rect {
    Rect { y: frame.y + TITLE + n as i32 * ROW, height: ROW, ..frame }
}

/// Rows that fit on screen. The rest is reached with the wheel.
fn visible(rows: usize, room: Rect) -> usize {
    rows.min(((room.height - TITLE) / ROW).max(1) as usize)
}

impl Game {
    /// Height of the buttons along the top.
    pub(super) fn top(&self, screen: (i32, i32)) -> i32 {
        if self.title.is_some() { 0 } else { toolbar::height(screen.0, self.sandbox) }
    }

    /// The screen between the two bars.
    fn room(&self, screen: (i32, i32)) -> Rect {
        let y = self.top(screen);
        Rect { x: 0, y, width: screen.0, height: (screen.1 - STATUS - y).max(0) }
    }

    pub(super) fn layout(&self, screen: (i32, i32)) -> Layout {
        Layout::new((screen.0, screen.1 - STATUS), self.top(screen))
    }

    /// The button under the mouse.
    fn pointed_button(&self, screen: (i32, i32)) -> Option<(Button, Rect)> {
        if self.title.is_some() {
            return None;
        }
        toolbar::buttons(screen.0, self.sandbox).into_iter().find(|(_, r)| r.contains(self.mouse))
    }

    /// Whether windows are on screen. The preview and the region hide them without closing them.
    fn windows_shown(&self) -> bool {
        !self.preview && !self.in_region
    }

    fn frame_of(&self, window: &Window, room: Rect) -> Rect {
        let size = match window.kind {
            Kind::Shelf(shelf) => (SHELF, TITLE + visible(self.rows(shelf), room) as i32 * ROW),
            Kind::Statistics(_) => panel::SIZE,
            Kind::Building(_) => ABOUT,
        };
        window.frame(size, room)
    }

    /// The topmost window under the mouse, and what the mouse is on.
    fn hit(&self, screen: (i32, i32)) -> Option<(usize, Hit)> {
        let room = self.room(screen);
        let mut frames = self.windows.iter().map(|w| self.frame_of(w, room)).enumerate();
        let found = frames.rfind(|(_, f)| self.windows_shown() && f.contains(self.mouse));
        let (i, frame) = found?;
        let on = |r: Rect| r.contains(self.mouse);
        let hit = if on(close_button(frame)) {
            Hit::Close
        } else if !on(body(frame)) {
            Hit::Title
        } else {
            match self.windows[i].kind {
                Kind::Shelf(_) => {
                    let n = (self.mouse.1 - frame.y - TITLE) / ROW;
                    Hit::Row(n as usize)
                }
                Kind::Statistics(tab) => {
                    let taxes = [-1, 1].into_iter().find(|s| on(panel::tax_button(frame, *s))).map(Hit::Tax);
                    let loans =
                        [-1, 1].into_iter().find(|s| on(panel::loan_button(frame, *s))).map(Hit::Loan);
                    let tabs = Tab::ALL.into_iter().find(|t| on(t.place(frame))).map(Hit::Tab);
                    tabs.or(taxes.or(loans).filter(|_| tab == Tab::Money)).unwrap_or(Hit::Body)
                }
                Kind::Building(_) => Hit::Body,
            }
        };
        Some((i, hit))
    }

    /// Whether the mouse is on something that lies over the map.
    pub(super) fn on_interface(&self, screen: (i32, i32)) -> bool {
        let held = self.windows.iter().any(Window::is_held);
        held || !self.room(screen).contains(self.mouse) || self.hit(screen).is_some()
    }

    /// Whether a button or window took the click.
    pub(super) fn click(&mut self, screen: (i32, i32)) -> bool {
        if self.title.is_some() && !self.preview && !self.in_region {
            if let Some(choice) = self.pointed_choice(screen) {
                self.pick(choice);
            }
            return true;
        }
        if let Some((button, _)) = self.pointed_button(screen) {
            self.press(button, screen);
            self.hear(Sound::Click);
            return true;
        }
        let Some((i, hit)) = self.hit(screen) else { return false };
        if !matches!(hit, Hit::Body | Hit::Title) {
            self.hear(Sound::Click);
        }
        // To the front.
        let mut window = self.windows.remove(i);
        match hit {
            Hit::Close => return true,
            Hit::Title => window.grab(self.mouse, self.frame_of(&window, self.room(screen))),
            Hit::Tab(tab) => window.kind = Kind::Statistics(tab),
            Hit::Tax(step) => self.change_tax(step),
            Hit::Loan(step) => self.change_loan(step),
            Hit::Row(n) if window.kind == Kind::Shelf(Shelf::Roads) => {
                if let Some(&road) = Road::ALL.get(window.first + n) {
                    let same = self.tool == Tool::Road(road);
                    (self.tool, self.drag) = (if same { Tool::None } else { Tool::Road(road) }, None);
                }
            }
            Hit::Row(n) => {
                let stock = if let Kind::Shelf(shelf) = window.kind { self.stock(shelf) } else { Vec::new() };
                if let Some(&chosen) = stock.get(window.first + n) {
                    let same = self.tool == Tool::Build && self.chosen == chosen;
                    // Clicking the chosen one again puts it down. The window stays.
                    self.tool = if same { Tool::None } else { Tool::Build };
                    (self.chosen, self.drag) = (chosen, None);
                }
            }
            Hit::Body => {}
        }
        self.windows.push(window);
        true
    }

    /// Clicks somewhere without a mouse, for pictures.
    pub fn click_at(&mut self, mouse: (i32, i32), screen: (i32, i32)) {
        self.point_at(mouse, screen);
        if !self.click(screen) {
            self.inspect();
        }
        self.move_windows(false);
        self.point_at(mouse, screen);
    }

    fn press(&mut self, button: Button, screen: (i32, i32)) {
        // Pressing the button of the tool in hand puts it away.
        let toggled = |game: &Self, tool| if game.tool == tool { Tool::None } else { tool };
        match button {
            Button::Menu => self.go_to_title(),
            Button::Pause => self.paused = !self.paused,
            Button::Speed => self.faster(),
            Button::Region if self.in_region => self.close_region(),
            Button::Region => self.open_region(),
            Button::Statistics => self.toggle_statistics(),
            Button::Tunnel => self.take(toggled(self, Tool::Tunnel)),
            Button::Zone(zone) => self.take(toggled(self, Tool::Zone(zone))),
            Button::Land(up) => self.take(toggled(self, Tool::Land(up))),
            Button::Trees => self.take(toggled(self, Tool::Trees)),
            Button::Bulldoze => self.take(toggled(self, Tool::Bulldoze)),
            // Taking no tool also closes the shelf.
            Button::Shelf(shelf) if self.shown_shelf() == Some(shelf) => self.take(Tool::None),
            Button::Shelf(shelf) => self.open_shelf(shelf, screen),
            Button::Views => self.next_view(),
            Button::SeeThrough => self.transparent = !self.transparent,
            Button::Sound => self.muted = !self.muted,
            Button::Help => self.help = !self.help,
        }
    }

    /// Whether the button should look pressed.
    fn is_on(&self, button: Button) -> bool {
        match button {
            Button::Menu => false,
            Button::Pause => self.paused,
            Button::Speed => false,
            Button::Region => self.in_region,
            Button::Statistics => self.windows_shown() && self.statistics().is_some(),
            Button::Tunnel => self.tool == Tool::Tunnel,
            Button::Zone(zone) => self.tool == Tool::Zone(zone),
            Button::Land(up) => self.tool == Tool::Land(up),
            Button::Trees => self.tool == Tool::Trees,
            Button::Bulldoze => self.tool == Tool::Bulldoze,
            Button::Shelf(Shelf::Roads) => {
                self.shown_shelf() == Some(Shelf::Roads) || matches!(self.tool, Tool::Road(_))
            }
            Button::Shelf(shelf) => {
                let holding = || self.chosen_building(Pos::new(0, 0)).map(|b| Shelf::of(b.purpose));
                self.shown_shelf() == Some(shelf) || (self.tool == Tool::Build && holding() == Some(shelf))
            }
            Button::Views => self.view.is_some(),
            Button::SeeThrough => self.transparent,
            Button::Sound => false,
            Button::Help => self.help,
        }
    }

    pub(super) fn faster(&mut self) {
        if self.paused {
            self.paused = false;
        } else {
            self.speed = self.speed % (SPEEDS.len() - 1) + 1;
        }
    }

    /// Places in `placeable` of everything on a shelf.
    fn stock(&self, shelf: Shelf) -> Vec<usize> {
        let purpose = |key: &String| self.designs.iter().find(|d| d.recipe == *key).map(|d| d.purpose);
        let on_it = |i: &usize| purpose(&self.placeable[*i]).is_some_and(|p| shelf.holds(p));
        (0..self.placeable.len()).filter(on_it).collect()
    }

    fn rows(&self, shelf: Shelf) -> usize {
        if shelf == Shelf::Roads { Road::ALL.len() } else { self.stock(shelf).len() }
    }

    /// Opens a window in front of the others, instead of an older one of the same sort.
    fn open(&mut self, window: Window) {
        let sort = std::mem::discriminant(&window.kind);
        self.windows.retain(|w| std::mem::discriminant(&w.kind) != sort);
        self.windows.push(window);
    }

    /// Opens a window below its button, without taking a building yet. Most roads are streets, so those
    /// can be drawn at once.
    pub fn open_shelf(&mut self, shelf: Shelf, screen: (i32, i32)) {
        self.take(Tool::None);
        let buttons = toolbar::buttons(screen.0, self.sandbox);
        let x = buttons.iter().find(|(b, _)| *b == Button::Shelf(shelf)).map_or(0, |(_, r)| r.x);
        self.open(Window::new(Kind::Shelf(shelf), x, 0));
        if shelf == Shelf::Roads {
            self.tool = Tool::Road(Road::Street);
        }
    }

    /// Shows another shelf in the window that is open, if there is one.
    pub(super) fn turn_to(&mut self, shelf: Shelf) {
        for window in &mut self.windows {
            if matches!(window.kind, Kind::Shelf(now) if now != shelf && now != Shelf::Everything) {
                (window.kind, window.first) = (Kind::Shelf(shelf), 0);
            }
        }
    }

    pub(super) fn shown_shelf(&self) -> Option<Shelf> {
        let shelf = |w: &Window| if let Kind::Shelf(shelf) = w.kind { Some(shelf) } else { None };
        self.windows.iter().find_map(shelf).filter(|_| self.windows_shown())
    }

    pub(super) fn close_shelf(&mut self) {
        self.windows.retain(|w| !matches!(w.kind, Kind::Shelf(_)));
    }

    /// For another city, where nothing on the old windows is true any more.
    pub(super) fn close_all_but_statistics(&mut self) {
        self.windows.retain(|w| matches!(w.kind, Kind::Statistics(_)));
    }

    /// Closes the window in front, if there is one. The statistics have their own key, and stay.
    pub(super) fn close_front(&mut self) -> bool {
        let front = self.windows.iter().rposition(|w| !matches!(w.kind, Kind::Statistics(_)));
        front.map(|i| self.windows.remove(i)).is_some()
    }

    pub(super) fn statistics(&self) -> Option<usize> {
        self.windows.iter().position(|w| matches!(w.kind, Kind::Statistics(_)))
    }

    /// Statistics start at the right edge, wherever that is.
    pub(super) fn new_statistics() -> Window {
        Window::new(Kind::Statistics(Tab::City), i32::MAX, 0)
    }

    pub(super) fn toggle_statistics(&mut self) {
        match self.statistics() {
            Some(i) if self.windows_shown() => drop(self.windows.remove(i)),
            Some(_) => {}
            None => self.open(Self::new_statistics()),
        }
    }

    pub(super) fn next_tab(&mut self) {
        match self.statistics().map(|i| &mut self.windows[i].kind) {
            Some(Kind::Statistics(tab)) => *tab = tab.next(),
            _ => self.toggle_statistics(),
        }
    }

    /// Opens the window about the building under the mouse, if there is one.
    pub(super) fn inspect(&mut self) {
        let Some(at) = self.hover.filter(|p| self.building_at(*p).is_some()) else { return };
        // The next building opens where the last window was left.
        match self.windows.iter_mut().find(|w| matches!(w.kind, Kind::Building(_))) {
            Some(window) => window.kind = Kind::Building(at),
            None => self.open(Window::new(Kind::Building(at), 12, 0)),
        }
    }

    pub(super) fn building_at(&self, p: Pos) -> Option<&Building> {
        match self.city.tile(p)?.cover {
            Cover::Building(id) => self.city.building(id),
            _ => None,
        }
    }

    /// Lets windows follow the mouse, and closes those about buildings that are gone.
    pub(super) fn move_windows(&mut self, down: bool) {
        let mouse = self.mouse;
        self.windows.iter_mut().for_each(|w| w.drag(mouse, down));
        let gone = |w: &Window| matches!(w.kind, Kind::Building(p) if self.building_at(p).is_none());
        if let Some(i) = self.windows.iter().position(gone) {
            self.windows.remove(i);
        }
    }

    /// Whether a window took the turn of the wheel.
    pub(super) fn scroll_window(&mut self, up: bool, screen: (i32, i32)) -> bool {
        let Some((i, _)) = self.hit(screen) else { return false };
        if let Kind::Shelf(shelf) = self.windows[i].kind {
            let rows = self.rows(shelf);
            let last = rows - visible(rows, self.room(screen));
            let first = self.windows[i].first;
            self.windows[i].first = if up { first.saturating_sub(1) } else { (first + 1).min(last) };
        }
        true
    }

    /// Puts the mouse somewhere, for pictures.
    pub fn point_at(&mut self, mouse: (i32, i32), screen: (i32, i32)) {
        self.mouse = mouse;
        let tile = self.tile_under((mouse.0 as f32, mouse.1 as f32), screen);
        self.hover = (self.city.tile(tile).is_some() && !self.on_interface(screen)).then_some(tile);
    }

    // ---- Drawing ----

    /// Marks the building that a window is about, and the area it serves.
    pub(super) fn draw_inspected(&self, art: &mut Art, screen: (i32, i32), items: &mut Vec<Item>) {
        let about = |w: &Window| if let Kind::Building(p) = w.kind { self.building_at(p) } else { None };
        let Some(b) = self.windows.iter().find_map(about) else { return };
        if let Use::Service(service) = b.purpose
            && self.tool == Tool::None
        {
            self.draw_reach(art, b, service, screen, items);
        }
        let marker = art.tile(self.style(), Key::Marker(Slope::FLAT));
        let tint = color(self.style().interface.accent);
        for p in footprint(b.origin, b.size) {
            let (x, y) = self.place(p, screen);
            items.push(Item::Sprite { slot: marker, x, y, zoom: self.camera.zoom(), tint });
        }
    }

    pub(super) fn draw_windows(&self, art: &mut Art, screen: (i32, i32), items: &mut Vec<Item>) {
        if !self.windows_shown() {
            return;
        }
        let interface = &self.style().interface;
        let (room, hit) = (self.room(screen), self.hit(screen));
        for (i, window) in self.windows.iter().enumerate() {
            let frame = self.frame_of(window, room);
            let hit = hit.filter(|(at, _)| *at == i).map(|(_, hit)| hit);
            let border =
                Rect { x: frame.x - 1, y: frame.y - 1, width: frame.width + 2, height: frame.height + 2 };
            items.push(fill(border, color(interface.muted)));
            items.push(fill(frame, color(interface.background)));
            items.push(fill(Rect { height: TITLE, ..frame }, faded(interface.muted, 70)));
            let close = close_button(frame);
            let tint = if hit == Some(Hit::Close) { interface.warning } else { interface.foreground };
            items.push(text("x", close.x + 10, close.y + 5, tint));
            let title = match window.kind {
                Kind::Shelf(Shelf::Roads) => {
                    self.draw_roads(art, window, frame, hit, items);
                    Shelf::Roads.name().into()
                }
                Kind::Shelf(shelf) => {
                    self.draw_shelf(art, window, shelf, frame, hit, items);
                    shelf.name().into()
                }
                Kind::Statistics(tab) => {
                    self.draw_statistics(art.rl, tab, frame, hit, items);
                    self.city.name().into()
                }
                Kind::Building(p) => match self.building_at(p) {
                    Some(b) => {
                        self.draw_about(art, p, b, frame, items);
                        self.library
                            .recipes
                            .get(&b.recipe)
                            .map_or("Unknown building".into(), |r| r.name.clone())
                    }
                    None => String::new(),
                },
            };
            let title = fitting(art.rl, &title, frame.width - TITLE - 24);
            items.push(text(&title, frame.x + 12, frame.y + 6, interface.foreground));
        }
    }

    fn draw_statistics(
        &self,
        rl: &RaylibHandle,
        tab: Tab,
        frame: Rect,
        hit: Option<Hit>,
        items: &mut Vec<Item>,
    ) {
        let interface = &self.style().interface;
        for each in Tab::ALL {
            let r = each.place(frame);
            let ink = if each == tab { interface.accent } else { interface.muted };
            if each == tab {
                items.push(fill(Rect { y: r.y + r.height - 3, height: 3, ..r }, color(interface.accent)));
            } else if hit == Some(Hit::Tab(each)) {
                items.push(fill(r, faded(interface.muted, 50)));
            }
            let x = r.x + (r.width - rl.measure_text(each.name(), TEXT)) / 2;
            items.push(text(each.name(), x, r.y + 5, ink));
        }
        let (tax, loan) = match hit {
            Some(Hit::Tax(step)) => (Some(step), None),
            Some(Hit::Loan(step)) => (None, Some(step)),
            _ => (None, None),
        };
        // Another window may lie over the graphs.
        let mouse = hit.map(|_| self.mouse);
        let panel =
            Panel { city: &self.city, stats: &self.stats, style: self.style(), mouse, tax, loan, frame };
        panel.draw(rl, tab, items);
    }

    /// Everything about one building, and what keeps it from growing.
    fn draw_about(&self, art: &mut Art, p: Pos, b: &Building, frame: Rect, items: &mut Vec<Item>) {
        let interface = &self.style().interface;
        let area = body(frame);
        let picture = Rect { x: area.x + 6, width: PICTURE, height: ROW, ..area };
        draw_small(&self.slices(art, &b.recipe, b.size, b.seed, b.facing), picture, items);
        let mut facts = vec![purpose_of(b)];
        if b.purpose.is_public() {
            facts.push(format!("{} a month", money(b.upkeep())));
        } else {
            facts.push(format!("Density {} of 3", b.level));
            let view = (self.city.view(p) * 100.0).round();
            let view = match b.purpose {
                Use::Residential if view > 0.0 => format!(", view +{view}%"),
                _ => String::new(),
            };
            facts.push(format!("Location {:.0}%{view}", self.city.appeal(p, b.purpose) * 100.0));
        }
        let x = picture.x + picture.width + 12;
        for (n, fact) in facts.iter().enumerate() {
            let ink = if n == 0 { interface.foreground } else { interface.muted };
            items.push(text(fact, x, area.y + 20 + n as i32 * 26, ink));
        }
        let (state, urgent) = self.state_of(p, b);
        let ink = if urgent { interface.warning } else { interface.accent };
        for (n, line) in wrap(&state, (frame.width - 24) as usize / 12).iter().enumerate() {
            items.push(text(line, area.x + 12, area.y + ROW + 4 + n as i32 * 26, ink));
        }
    }

    /// How a building is doing, and whether that is a problem.
    fn state_of(&self, p: Pos, b: &Building) -> (String, bool) {
        let people = self.stats.residents;
        if let Some(days) = self.city.repair(b) {
            return (format!("Damaged. Closed for repairs for {days} more days"), true);
        }
        match b.purpose {
            Use::Service(service) => {
                let share = self.stats.coverage[service as usize] * 100.0;
                return (format!("All of these together reach {share:.0}% of the people"), false);
            }
            Use::Government => {
                let useful = (people / PEOPLE_PER_OFFICE).min(3);
                return match self.stats.offices > useful {
                    true if useful < 3 => {
                        let next = thousands((useful + 1) * PEOPLE_PER_OFFICE);
                        (format!("More government than needed before {next} people"), false)
                    }
                    true => ("More government than this city needs".into(), false),
                    false => (format!("People accept {}% taxes", self.stats.fair_tax), false),
                };
            }
            Use::Culture => return (format!("{} visitors in the whole city", self.stats.visitors), false),
            Use::Landmark(_) => {
                let reach = FAME_REACH as i32;
                return (
                    format!("People come to see it, and land within {reach} tiles is worth more"),
                    false,
                );
            }
            Use::Civic => return ("Makes the land around it more attractive".into(), false),
            Use::Residential | Use::Commercial | Use::Industrial => {}
        }
        if self.city.is_burning(b) {
            return match self.city.is_served(p, Service::Fire) {
                true => ("On fire. Firefighters are here, but jams slow them down".into(), true),
                false => ("On fire, and no fire station reaches it. It will be lost".into(), true),
            };
        }
        if !self.city.has_road(b.origin, b.size) {
            return ("No road nearby. It will be abandoned".into(), true);
        }
        let missing = self.city.missing(p, b.purpose, people);
        if !missing.is_empty() {
            let names: Vec<&str> = missing.iter().map(|s| service_name(*s)).collect();
            return (format!("Needs {}", names.join(", ")), true);
        }
        let next = b.level + 1;
        if !self.designs.iter().any(|d| d.purpose == b.purpose && d.level == next) {
            return ("As dense as it gets".into(), false);
        }
        let needed = LEVEL_AT[next as usize - 1];
        if people < needed {
            return (format!("Can grow denser at {} people", thousands(needed)), false);
        }
        if self.city.appeal(p, b.purpose) <= APPEAL_FOR[next as usize - 1] {
            let (smoke, crime, jam) = (self.city.pollution(p), self.city.crime(p), self.city.jam(p));
            let troubles = match b.purpose {
                Use::Residential => [(0.6 * smoke, "smoke"), (0.3 * crime, "crime"), (0.12 * jam, "jams")],
                _ => [(0.15 * smoke, "smoke"), (0.3 * crime, "crime"), (0.15 * jam, "jams")],
            };
            let worst = troubles.into_iter().max_by(|a, b| a.0.total_cmp(&b.0));
            return match worst.filter(|(weight, _)| *weight > 0.08) {
                Some((_, trouble)) => (format!("Held back by {trouble}. Press o to see it on the map"), true),
                None => ("Could grow denser in a better location. Parks help".into(), false),
            };
        }
        let demand = self.stats.demand[match b.purpose {
            Use::Residential => 0,
            Use::Commercial => 1,
            _ => 2,
        }];
        match demand {
            d if d < -0.2 => ("Not needed any more, and may close".into(), true),
            d if d <= 0.2 => ("Will grow denser when demand is higher".into(), false),
            _ => ("Ready to grow denser, if there is room".into(), false),
        }
    }

    /// Roads to choose from: a picture of each kind, its price and how much it carries.
    fn draw_roads(
        &self,
        art: &mut Art,
        window: &Window,
        frame: Rect,
        hit: Option<Hit>,
        items: &mut Vec<Item>,
    ) {
        let (style, shown) = (self.style(), ((frame.height - TITLE) / ROW) as usize);
        let interface = &style.interface;
        for (n, &road) in Road::ALL.iter().skip(window.first).take(shown).enumerate() {
            let row = row(frame, n);
            let muted =
                shade_row(row, self.tool == Tool::Road(road), hit == Some(Hit::Row(n)), interface, items);
            let slot =
                art.tile(style, Key::Road(RoadTile::new(road_kind(road), EAST | WEST), 1, Slope::FLAT));
            let pieces = [0, 1, 2].map(|x| Slice { x, y: 0, slot });
            let picture = Rect { x: row.x + 6, width: PICTURE, ..row };
            draw_small(&pieces, picture, items);

            let x = picture.x + picture.width + 12;
            items.push(text(road_name(road), x, row.y + 20, interface.foreground));
            let price = format!("{} a tile", money(road.price()));
            let after = x + art.rl.measure_text(&price, TEXT) + 14;
            items.push(text(&price, x, row.y + 46, interface.accent));
            let monthly = format!("${:.2} a month", road.upkeep());
            items.push(text(&monthly, after, row.y + 46, muted));
            let trips = thousands(road.capacity() as i64);
            let about = match road {
                Road::Street => format!("{trips} trips a day"),
                Road::Avenue => format!("{trips} trips, with trees"),
                Road::Highway => format!("{trips} trips, fast, loud"),
            };
            items.push(text(&about, x, row.y + 72, muted));
        }
    }

    /// Buildings to choose from: a picture of each one, its price and what it does.
    fn draw_shelf(
        &self,
        art: &mut Art,
        window: &Window,
        shelf: Shelf,
        frame: Rect,
        hit: Option<Hit>,
        items: &mut Vec<Item>,
    ) {
        let (interface, stock) = (&self.style().interface, self.stock(shelf));
        let shown = ((frame.height - TITLE) / ROW) as usize;
        if shown < stock.len() {
            let place = format!("{} to {} of {}", window.first + 1, window.first + shown, stock.len());
            let x = frame.x + frame.width - 44 - art.rl.measure_text(&place, TEXT);
            items.push(text(&place, x, frame.y + 6, interface.muted));
        }
        for (n, &i) in stock.iter().skip(window.first).take(shown).enumerate() {
            let row = row(frame, n);
            let key = &self.placeable[i];
            let (Some(recipe), Some(building)) =
                (self.library.recipes.get(key), self.building_of(key, Pos::new(0, 0)))
            else {
                continue;
            };
            let is_chosen = self.tool == Tool::Build && self.chosen == i;
            let muted = shade_row(row, is_chosen, hit == Some(Hit::Row(n)), interface, items);
            let picture = Rect { x: row.x + 6, width: PICTURE, ..row };
            let slices = self.slices(art, key, building.size, self.seed, building.facing);
            draw_small(&slices, picture, items);

            let x = picture.x + picture.width + 12;
            let name = fitting(art.rl, &recipe.name, row.x + row.width - x - 8);
            items.push(text(&name, x, row.y + 20, interface.foreground));
            let price = self.city.cost(&Command::Build(building.clone()));
            let tint = if price > self.city.funds() { interface.warning } else { interface.accent };
            let price = money(price);
            let after = x + art.rl.measure_text(&price, TEXT) + 14;
            items.push(text(&price, x, row.y + 46, tint));
            if building.upkeep() > 0 {
                let monthly = format!("{} a month", money(building.upkeep()));
                items.push(text(&monthly, after, row.y + 46, muted));
            }
            let (purpose, is_missing) = self.offer(&building);
            let ink = if is_missing { interface.warning } else { muted };
            items.push(text(&purpose, x, row.y + 72, ink));
        }
    }

    /// What a building on the shelf is good for, or why the city cannot have it, and which of the two.
    fn offer(&self, b: &Building) -> (String, bool) {
        let Use::Landmark(landmark) = b.purpose else { return (purpose_of(b), false) };
        if self.city.has_landmark(landmark) {
            return ("Stands already".into(), false);
        }
        if let Some(wish) = landmark.wish(&self.stats).filter(|_| !self.sandbox) {
            return (wish_text(wish), true);
        }
        let place = match landmark {
            Landmark::Lighthouse => "Beside water".into(),
            Landmark::Observatory => format!("On a hill, {OBSERVATORY_HEIGHT} steps up"),
            _ => purpose_of(b),
        };
        (place, false)
    }

    pub(super) fn draw_buttons(&self, art: &mut Art, screen: (i32, i32), items: &mut Vec<Item>) {
        let style = self.style();
        let interface = &style.interface;
        let height = self.top(screen);
        let mut fill = |x, y, width, height, color| items.push(Item::Fill { x, y, width, height, color });
        fill(0, 0, screen.0, height, color(interface.background));
        fill(0, height - 1, screen.0, 1, faded(interface.muted, 160));
        let pointed = self.pointed_button(screen);
        for (button, r) in toolbar::buttons(screen.0, self.sandbox) {
            let here = pointed.is_some_and(|(b, _)| b == button);
            let mut fill = |x, y, width, height, color| items.push(Item::Fill { x, y, width, height, color });
            if self.is_on(button) {
                fill(r.x, r.y, r.width, r.height, faded(interface.accent, 50));
                fill(r.x, r.y + r.height - 3, r.width, 3, color(interface.accent));
            } else if here {
                fill(r.x, r.y, r.width, r.height, faded(interface.muted, 70));
            }
            let slot = art.tile(style, Key::Icon(button.icon(self.paused, self.speed, self.muted)));
            let (x, y) = r.middle();
            items.push(Item::Sprite { slot, x, y: y - 1, zoom: 1.0, tint: Color::WHITE });
        }
        // An open window already says what the button does.
        let Some((button, r)) =
            pointed.filter(|(b, _)| !matches!(b, Button::Shelf(s) if self.shown_shelf() == Some(*s)))
        else {
            return;
        };
        let (name, key) = button.label();
        let (first, second) = (art.rl.measure_text(name, TEXT), art.rl.measure_text(key, TEXT));
        let width = first + second + 36;
        let (x, y) = (r.x.min(screen.0 - width - 2).max(2), height + 4);
        items.push(Item::Fill {
            x: x - 1,
            y: y - 1,
            width: width + 2,
            height: 32,
            color: color(interface.muted),
        });
        items.push(Item::Fill { x, y, width, height: 30, color: color(interface.background) });
        items.push(Item::Text { text: name.into(), x: x + 12, y: y + 5, color: color(interface.foreground) });
        let x = x + first + 24;
        items.push(Item::Text { text: key.into(), x, y: y + 5, color: color(interface.accent) });
    }
}

pub(super) fn fill(r: Rect, color: Color) -> Item {
    Item::Fill { x: r.x, y: r.y, width: r.width, height: r.height, color }
}

pub(super) fn text(text: &str, x: i32, y: i32, ink: Rgb) -> Item {
    Item::Text { text: text.into(), x, y, color: color(ink) }
}

/// Marks the chosen row of a list, or the one under the mouse.
/// Returns the colour for its less important text, which has to stand out from the shade.
fn shade_row(
    row: Rect,
    is_chosen: bool,
    is_pointed: bool,
    interface: &Interface,
    items: &mut Vec<Item>,
) -> Rgb {
    if is_chosen {
        items.push(fill(row, faded(interface.accent, 50)));
        items.push(fill(Rect { width: 3, ..row }, color(interface.accent)));
    } else if is_pointed {
        items.push(fill(row, faded(interface.muted, 50)));
    }
    let lift = if is_chosen || is_pointed { 0.55 } else { 0.0 };
    interface.muted.mix(interface.foreground, lift)
}

/// What a building is good for, in a few words.
fn purpose_of(b: &Building) -> String {
    match b.purpose {
        Use::Service(service) => format!("Reaches {} tiles", service.reach()),
        // Short enough for the window. Not "Room for": people took culture for something that lowers taxes.
        Use::Government => format!("+1% tax from {} people", thousands(PEOPLE_PER_OFFICE)),
        Use::Culture => format!("{} visitors, who shop", b.seats()),
        Use::Landmark(_) => "Raises land value".into(),
        Use::Civic => "Homes and shops like it".into(),
        Use::Residential => format!("{} people", b.people()),
        Use::Commercial | Use::Industrial => format!("{} jobs", b.people()),
    }
}

/// Shortens text that is too wide.
pub(super) fn fitting(rl: &RaylibHandle, text: &str, width: i32) -> String {
    let mut text = text.to_string();
    while rl.measure_text(&text, TEXT) > width && text.pop().is_some() {}
    text
}

/// A building in the middle of a small space, as large as sharp pixels allow.
fn draw_small(slices: &[Slice], space: Rect, items: &mut Vec<Item>) {
    let place = |s: &Slice| ((s.x - s.y) * 32, (s.x + s.y) * 16);
    let edges = slices.iter().map(|s| {
        let ((x, y), slot) = (place(s), s.slot);
        [x + slot.left, y + slot.top, -(x + slot.left + slot.width), -(y + slot.top + slot.height)]
    });
    let Some([left, top, right, bottom]) =
        edges.reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2]), a[3].min(b[3])])
    else {
        return;
    };
    let (width, height) = ((-right - left) as f32, (-bottom - top) as f32);
    let fits = |z: &f32| width * z <= space.width as f32 && height * z <= (space.height - 4) as f32;
    let zoom = [1.0, 0.5].into_iter().find(fits).unwrap_or(0.25);
    let (x, y) = space.middle();
    let x = x - ((left - right) as f32 * zoom / 2.0) as i32;
    let y = y - ((top - bottom) as f32 * zoom / 2.0) as i32;
    for s in slices {
        let (dx, dy) = place(s);
        let (x, y) = (x + (dx as f32 * zoom) as i32, y + (dy as f32 * zoom) as i32);
        items.push(Item::Sprite { slot: s.slot, x, y, zoom, tint: Color::WHITE });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty(side: i32) -> Game {
        Game::with_city(City::flat(side, side), Library::load(), false)
    }

    /// Where the window in front is.
    fn front(game: &Game) -> Rect {
        game.frame_of(game.windows.last().unwrap(), game.room(SCREEN))
    }

    /// Clicks in the middle of something, like a player would.
    fn click(game: &mut Game, place: Rect) -> bool {
        game.mouse = place.middle();
        game.click(SCREEN)
    }

    const SCREEN: (i32, i32) = (1280, 720);

    fn button(game: &Game, wanted: Button) -> Rect {
        toolbar::buttons(SCREEN.0, game.sandbox).into_iter().find(|(b, _)| *b == wanted).unwrap().1
    }

    #[test]
    fn a_building_is_chosen_by_clicking_and_the_map_is_left_alone() {
        let mut game = empty(12);
        let culture = button(&game, Button::Shelf(Shelf::Culture));
        assert!(click(&mut game, culture));
        assert!(game.tool == Tool::None && game.is_on(Button::Shelf(Shelf::Culture)));
        let stock = game.stock(Shelf::Culture);
        let row = row(front(&game), stock.len() - 1);
        assert!(click(&mut game, row) && game.on_interface(SCREEN));
        let building = game.chosen_building(Pos::new(0, 0)).unwrap();
        assert_eq!((building.recipe.as_str(), building.purpose), ("stadium", Use::Culture));
        assert!(game.tool == Tool::Build && game.shown_shelf().is_some(), "stays open for the next one");

        assert!(click(&mut game, row));
        assert!(game.tool == Tool::None && game.shown_shelf().is_some());

        // A key for another kind turns the page.
        game.take_public(Use::Government);
        assert_eq!(game.shown_shelf(), Some(Shelf::Government));
        // Another tool closes the window. The same button again puts the tool away.
        let tunnel = button(&game, Button::Tunnel);
        assert!(click(&mut game, tunnel));
        assert!(game.tool == Tool::Tunnel && game.shown_shelf().is_none());
        assert!(click(&mut game, tunnel));
        assert!(game.tool == Tool::None);
        game.mouse = (600, 400);
        assert!(!game.click(SCREEN) && !game.on_interface(SCREEN));
    }

    #[test]
    fn roads_are_chosen_from_their_own_window() {
        let mut game = empty(12);
        let roads = button(&game, Button::Shelf(Shelf::Roads));
        assert!(click(&mut game, roads));
        assert!(game.tool == Tool::Road(Road::Street) && game.shown_shelf() == Some(Shelf::Roads));
        let highway = row(front(&game), 2);
        assert!(click(&mut game, highway));
        assert!(game.tool == Tool::Road(Road::Highway) && game.shown_shelf().is_some());
        // The key goes on from there, and the window follows.
        game.take(Tool::Road(game.next_road()));
        assert!(game.tool == Tool::Road(Road::Street) && game.shown_shelf() == Some(Shelf::Roads));
        // A key for a building turns the page, and the button leads back.
        game.take_public(Use::Culture);
        assert_eq!(game.shown_shelf(), Some(Shelf::Culture));
        assert!(click(&mut game, roads) && game.shown_shelf() == Some(Shelf::Roads));
        assert!(click(&mut game, roads));
        assert!(game.tool == Tool::None && game.shown_shelf().is_none());
    }

    #[test]
    fn statistics_have_tabs_and_taxes_can_be_clicked() {
        let mut game = empty(12);
        let frame = front(&game);
        assert_eq!(frame.x + frame.width, SCREEN.0, "at the right edge");
        // The tax buttons are only there on the page about money.
        assert!(click(&mut game, panel::tax_button(frame, 1)));
        assert_eq!(game.city.tax(), 7);
        assert!(click(&mut game, Tab::Money.place(frame)));
        assert!(click(&mut game, panel::tax_button(frame, 1)));
        assert!(click(&mut game, panel::tax_button(frame, 1)));
        assert!(click(&mut game, panel::tax_button(frame, -1)));
        assert_eq!(game.city.tax(), 8);
        let funds = game.city.funds();
        assert!(click(&mut game, panel::loan_button(frame, 1)));
        assert!(click(&mut game, panel::loan_button(frame, 1)));
        assert!(click(&mut game, panel::loan_button(frame, -1)));
        assert_eq!(game.city.loan().map(|loan| loan.owed), Some(LOAN_STEP));
        assert_eq!(game.city.funds(), funds + LOAN_STEP);
        game.next_tab();
        assert!(game.windows[0].kind == Kind::Statistics(Tab::Graphs));
        assert!(click(&mut game, close_button(frame)) && game.windows.is_empty());
        game.toggle_statistics();
        assert_eq!(game.windows.len(), 1);
    }

    #[test]
    fn clicking_a_building_opens_its_window_until_it_is_gone() {
        let mut game = empty(12);
        let mut house = game.chosen_building(Pos::new(3, 3)).unwrap();
        (house.purpose, house.size) = (Use::Residential, (1, 1));
        game.order(Command::Build(house)).unwrap();
        game.hover = Some(Pos::new(8, 8));
        game.inspect();
        assert_eq!(game.windows.len(), 1, "empty land has no window");
        game.hover = Some(Pos::new(3, 3));
        game.inspect();
        game.inspect();
        assert_eq!(game.windows.len(), 2);
        let b = game.building_at(Pos::new(3, 3)).unwrap();
        assert!(game.state_of(Pos::new(3, 3), b).0.contains("road"));
        // The window in front gets the click, even where another one lies below.
        let culture = button(&game, Button::Shelf(Shelf::Culture));
        assert!(click(&mut game, culture));
        assert!(game.windows.len() == 3 && matches!(game.windows[2].kind, Kind::Shelf(_)));
        game.close_front();
        game.order(Command::Bulldoze(Pos::new(3, 3))).unwrap();
        game.move_windows(false);
        assert_eq!(game.windows.len(), 1);
        game.close_front();
        assert_eq!(game.windows.len(), 1, "escape leaves the statistics alone");
    }

    #[test]
    fn every_public_building_is_on_exactly_one_shelf() {
        let game = empty(6);
        let shelves = [Shelf::Services, Shelf::Government, Shelf::Culture, Shelf::Landmarks, Shelf::Parks];
        let mut all: Vec<usize> = shelves.iter().flat_map(|s| game.stock(*s)).collect();
        all.sort();
        assert_eq!(all, (0..game.placeable.len()).collect::<Vec<_>>());
        assert_eq!(game.stock(Shelf::Everything), all);
    }
}
