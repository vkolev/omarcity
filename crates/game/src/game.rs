//! Tools, keys and everything on screen.

use crate::atlas::{Atlas, Key, Slice, VARIATIONS};
use crate::camera::Camera;
use crate::canvas::{Item, TEXT, color, faded};
use crate::demo;
use crate::library::Library;
use crate::panel::{self, GOALS, Panel};
use crate::store;
use crate::traffic::{Traffic, bridge_at};
use omarcity_art::{Edge, Recipe, Rgb, Style};
use omarcity_sim::{
    Building, Change, City, Command, Cover, Design, Ground, Pos, Refused, Stats, Use, footprint, noise_hash,
};
use raylib::prelude::*;
use std::path::PathBuf;

const MAP: i32 = 96;
const BAR: i32 = 32;
const KEYS: [(&str, &str); 20] = [
    ("r", "road, drag a line"),
    ("1", "homes, drag an area"),
    ("2", "shops and offices"),
    ("3", "industry"),
    ("n", "public building, again for the next"),
    ("v", "another variation of it"),
    ("t", "plant trees"),
    ("b", "bulldoze, twice to clear a zone"),
    ("esc", "put the tool away"),
    ("space", "pause"),
    ("f", "faster, then slow again"),
    ("g", "statistics"),
    ("[ ]", "lower or raise taxes"),
    ("wasd", "move, or arrows, or right drag"),
    ("wheel", "zoom, or + and -"),
    ("x", "see-through buildings"),
    ("p", "preview every building"),
    ("y", "next style"),
    ("ctrl s", "save, also done for you"),
    ("super w", "save and quit"),
];
/// Days per second at each speed.
const SPEEDS: [f32; 4] = [0.0, 5.0, 15.0, 45.0];
pub const MONTHS: [&str; 12] =
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
/// How fast traffic moves at each speed. Less than the calendar, so it stays pleasant to watch.
const TRAFFIC_SPEEDS: [f32; 4] = [0.0, 1.0, 1.6, 2.4];
const SAVE_EVERY: f64 = 60.0;
/// Seconds that growth floats above the map.
const CHANGE_SHOWN: f64 = 1.8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// The saved city, or a new one if there is none.
    Continue,
    New,
    /// A ready-made town. Never saved.
    Demo,
    /// Every building and endless money. Never saved.
    Sandbox,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    None,
    Road,
    Trees,
    Bulldoze,
    Zone(Use),
    Build,
}

pub struct Game {
    city: City,
    library: Library,
    /// Every recipe, for the preview.
    menu: Vec<String>,
    /// Recipes the player can place by hand.
    placeable: Vec<String>,
    designs: Vec<Design>,
    stats: Stats,
    sandbox: bool,
    /// Where to save. None for towns that are only for trying things out.
    save_to: Option<PathBuf>,
    next_save: f64,
    /// Index into `SPEEDS`. Pausing keeps it for later.
    speed: usize,
    paused: bool,
    /// Days that should have passed but have not yet.
    owed: f32,
    /// Growth to show on the map for a moment, and when it happened.
    changes: Vec<(Change, f64)>,
    traffic: Traffic,
    /// The most people this city has had, so each goal is celebrated once.
    peak: i64,
    statistics: bool,
    /// Height of the statistics panel as last drawn, so clicks on it do not reach the map.
    panel_height: i32,
    mouse: (i32, i32),
    /// A short message, and when it goes away.
    notice: Option<(String, f64)>,
    style: String,
    pub atlas: Atlas,
    pub camera: Camera,
    pub preview: bool,
    pub transparent: bool,
    help: bool,
    tool: Tool,
    /// Index into `placeable`.
    chosen: usize,
    seed: u32,
    hover: Option<Pos>,
    drag: Option<Pos>,
    scroll: i32,
    preview_height: i32,
    clock: f64,
    next_check: f64,
}

impl Game {
    /// `keep` is false when nothing may be written, for example when only taking a picture.
    pub fn new(start: Start, seed: u32, keep: bool) -> Result<Self, String> {
        let path = matches!(start, Start::Continue | Start::New).then(store::default_path).flatten();
        let saved = match &path {
            Some(path) if start == Start::Continue => store::load(path)?,
            _ => None,
        };
        let mut kept = None;
        if let (Start::New, true, Some(path)) = (start, keep, &path) {
            kept = store::set_aside(path)?;
        }
        let library = Library::load();
        let city = saved.unwrap_or_else(|| {
            let mut city = City::generate(MAP, MAP, seed);
            match start {
                Start::Demo => demo::town(&library, &mut city, Pos::new(MAP / 2, MAP / 2)),
                Start::Sandbox => city.set_funds(1_000_000_000),
                _ => {}
            }
            city
        });
        let mut game = Self::with_city(city, library, start == Start::Sandbox);
        game.save_to = path.filter(|_| keep);
        if let Some(kept) = kept {
            game.tell(format!("Your old city is kept in {}", kept.display()));
        }
        Ok(game)
    }

    fn with_city(city: City, library: Library, sandbox: bool) -> Self {
        // Look at the middle of town, or of the map when there is no town yet.
        let homes = city.buildings().count().max(1) as i32;
        let total = city.buildings().fold((0, 0), |t, b| (t.0 + b.origin.x, t.1 + b.origin.y));
        let middle = match city.building_count() {
            0 => Pos::new(city.width() / 2, city.height() / 2),
            _ => Pos::new(total.0 / homes, total.1 / homes),
        };
        let mut game = Self {
            stats: city.stats(),
            city,
            library,
            menu: Vec::new(),
            placeable: Vec::new(),
            designs: Vec::new(),
            sandbox,
            save_to: None,
            next_save: SAVE_EVERY,
            speed: 1,
            paused: false,
            owed: 0.0,
            changes: Vec::new(),
            traffic: Traffic::default(),
            peak: 0,
            statistics: true,
            panel_height: 0,
            mouse: (0, 0),
            notice: None,
            style: "classic".into(),
            atlas: Atlas::default(),
            camera: Camera::looking_at(middle),
            preview: false,
            transparent: false,
            help: false,
            tool: Tool::None,
            chosen: 0,
            seed: 0,
            hover: None,
            drag: None,
            scroll: 0,
            preview_height: 0,
            clock: 0.0,
            next_check: 0.0,
        };
        let best = game.city.history().iter().map(|m| m.residents).max().unwrap_or(0);
        game.peak = best.max(game.stats.residents);
        game.read_library();
        game
    }

    fn read_library(&mut self) {
        let chosen = self.placeable.get(self.chosen).cloned();
        self.designs = self.library.designs();
        self.menu = self.library.menu();
        let by_hand = |key: &&String| {
            self.sandbox || self.designs.iter().any(|d| d.recipe == **key && d.purpose == Use::Civic)
        };
        self.placeable = self.menu.iter().filter(by_hand).cloned().collect();
        self.chosen = self.placeable.iter().position(|k| Some(k) == chosen.as_ref()).unwrap_or(0);
        self.atlas.clear();
        match self.library.problems.len() {
            0 => {}
            1 => self.tell("1 file has a mistake, press p".into()),
            n => self.tell(format!("{n} files have mistakes, press p")),
        }
    }

    fn tell(&mut self, message: String) {
        self.notice = Some((message, self.clock + 4.0));
    }

    /// Lets days pass without a window, for pictures.
    pub fn skip_days(&mut self, days: u32) {
        for _ in 0..days {
            let news = self.city.tick(&self.designs);
            self.changes.extend(news.into_iter().map(|change| (change, self.clock)));
        }
        // Pictures show the growth of the last few days only.
        let old = self.changes.len().saturating_sub(5);
        self.changes.drain(..old);
        // Let the streets fill up.
        self.stats = self.city.stats();
        (0..600).for_each(|_| self.traffic.update(&self.city, &self.stats, 0.05));
        self.stats = self.city.stats();
    }

    /// Saves if this city is meant to be kept.
    pub fn save(&mut self) -> Result<bool, String> {
        self.next_save = self.clock + SAVE_EVERY;
        match &self.save_to {
            Some(path) => store::save(path, &self.city).map(|()| true),
            None => Ok(false),
        }
    }

    fn save_and_tell(&mut self, always: bool) {
        match self.save() {
            Ok(true) if always => self.tell("Saved".into()),
            Ok(false) if always => self.tell("Demo and sandbox cities are not saved".into()),
            Err(why) => self.tell(why),
            _ => {}
        }
    }

    pub fn use_style(&mut self, name: &str) -> bool {
        let exists = self.library.styles.contains_key(name);
        if exists {
            self.style = name.into();
            self.atlas.clear();
        }
        exists
    }

    pub fn background(&self) -> Rgb {
        self.style().interface.background
    }

    fn style(&self) -> &Style {
        // Built-in styles are always present, so there is always one to fall back on.
        self.library.styles.get(&self.style).unwrap_or_else(|| &self.library.styles["classic"])
    }

    // ---- Input ----

    pub fn update(&mut self, rl: &mut RaylibHandle, screen: (i32, i32)) {
        use KeyboardKey::*;
        self.clock = rl.get_time();
        if self.clock >= self.next_check {
            self.next_check = self.clock + 0.5;
            if self.library.refresh() {
                self.read_library();
            }
        }
        if self.clock >= self.next_save {
            self.save_and_tell(false);
        }
        self.notice = self.notice.take().filter(|(_, until)| self.clock < *until);
        self.pass_time(rl.get_frame_time());

        // Follow the letters on the keyboard, not their positions, so every layout works.
        while let Some(letter) = rl.get_char_pressed() {
            match letter {
                'r' => self.take(Tool::Road),
                't' => self.take(Tool::Trees),
                'b' => self.take(Tool::Bulldoze),
                'n' if self.tool == Tool::Build => self.choose(1),
                'n' => self.take(Tool::Build),
                'v' => self.seed = (self.seed + 1) % VARIATIONS,
                '1' => self.take(Tool::Zone(Use::Residential)),
                '2' => self.take(Tool::Zone(Use::Commercial)),
                '3' => self.take(Tool::Zone(Use::Industrial)),
                ' ' => self.paused = !self.paused,
                'f' if self.paused => self.paused = false,
                'f' => self.speed = self.speed % (SPEEDS.len() - 1) + 1,
                'g' => self.statistics = !self.statistics,
                '[' => self.change_tax(-1),
                ']' => self.change_tax(1),
                'x' => self.transparent = !self.transparent,
                'p' => {
                    self.preview = !self.preview;
                    self.drag = None;
                }
                'y' => self.next_style(),
                '?' => self.help = !self.help,
                _ => {}
            }
        }
        let control = rl.is_key_down(KEY_LEFT_CONTROL) || rl.is_key_down(KEY_RIGHT_CONTROL);
        if control && rl.is_key_pressed(KEY_S) {
            self.save_and_tell(true);
        }
        if rl.is_key_pressed(KEY_TAB) {
            let back = rl.is_key_down(KEY_LEFT_SHIFT) || rl.is_key_down(KEY_RIGHT_SHIFT);
            if self.tool == Tool::Build {
                self.choose(if back { -1 } else { 1 });
            } else {
                self.take(Tool::Build);
            }
        }
        if rl.is_key_pressed(KEY_ESCAPE) {
            // One thing at a time: a drag, then help, then the preview, then the tool.
            if self.drag.take().is_some() {
            } else if self.help {
                self.help = false;
            } else if self.preview {
                self.preview = false;
            } else {
                self.tool = Tool::None;
            }
        }

        let wheel = rl.get_mouse_wheel_move();
        if self.preview {
            let page = if rl.is_key_down(KEY_DOWN) || rl.is_key_down(KEY_S) { 14 } else { 0 }
                - if rl.is_key_down(KEY_UP) || rl.is_key_down(KEY_W) { 14 } else { 0 };
            let most = (self.preview_height - screen.1).max(0);
            self.scroll = (self.scroll + page - (wheel * 90.0) as i32).clamp(0, most);
            self.hover = None;
            return;
        }
        self.move_camera(rl, wheel, screen);
        self.use_mouse(rl, screen);
    }

    fn pass_time(&mut self, seconds: f32) {
        if !self.paused && !self.preview && !self.help {
            self.owed += seconds.min(0.1) * SPEEDS[self.speed];
            self.traffic.update(&self.city, &self.stats, seconds.min(0.1) * TRAFFIC_SPEEDS[self.speed]);
        }
        while self.owed >= 1.0 {
            self.owed -= 1.0;
            let news = self.city.tick(&self.designs);
            self.changes.extend(news.into_iter().map(|change| (change, self.clock)));
        }
        self.stats = self.city.stats();
        self.changes.retain(|(_, since)| self.clock - since < CHANGE_SHOWN);
        let people = self.stats.residents;
        if let Some((goal, meaning)) = GOALS.iter().rfind(|(g, _)| self.peak < *g && *g <= people) {
            self.tell(format!("{} people! {meaning}", thousands(*goal)));
        }
        self.peak = self.peak.max(people);
    }

    fn change_tax(&mut self, step: i32) {
        self.city.set_tax((self.city.tax() as i32 + step).max(0) as u8);
        let income = self.city.stats().income;
        self.tell(format!("Taxes {}%, {} a month", self.city.tax(), money(income)));
    }

    /// Carries out a command and explains the refusals a player could not guess.
    fn order(&mut self, command: Command) -> Result<(), Refused> {
        let result = self.city.apply(command);
        if result == Err(Refused::TooExpensive) {
            self.tell("Not enough money".into());
        }
        result
    }

    fn take(&mut self, tool: Tool) {
        self.tool = tool;
        self.drag = None;
        self.preview = false;
    }

    fn choose(&mut self, step: i32) {
        let count = self.placeable.len().max(1) as i32;
        self.chosen = (self.chosen as i32 + step).rem_euclid(count) as usize;
    }

    fn next_style(&mut self) {
        let names: Vec<String> = self.library.styles.keys().cloned().collect();
        let now = names.iter().position(|n| *n == self.style).unwrap_or(0);
        let next = names[(now + 1) % names.len()].clone();
        self.use_style(&next);
    }

    fn move_camera(&mut self, rl: &mut RaylibHandle, wheel: f32, screen: (i32, i32)) {
        use KeyboardKey::*;
        let map = (self.city.width(), self.city.height());
        // Control is for shortcuts, so saving does not also move the map.
        let shortcut = rl.is_key_down(KEY_LEFT_CONTROL) || rl.is_key_down(KEY_RIGHT_CONTROL);
        let held =
            |keys: [KeyboardKey; 2]| (!shortcut && keys.iter().any(|k| rl.is_key_down(*k))) as i32 as f32;
        // Long pauses must not turn into one giant step.
        let speed = 900.0 * rl.get_frame_time().min(0.05);
        let dx = held([KEY_RIGHT, KEY_D]) - held([KEY_LEFT, KEY_A]);
        let dy = held([KEY_DOWN, KEY_S]) - held([KEY_UP, KEY_W]);
        self.camera.pan(dx * speed, dy * speed, map);
        if rl.is_mouse_button_down(MouseButton::MOUSE_BUTTON_RIGHT)
            || rl.is_mouse_button_down(MouseButton::MOUSE_BUTTON_MIDDLE)
        {
            let moved = rl.get_mouse_delta();
            self.camera.pan(-moved.x, -moved.y, map);
        }

        let mouse = rl.get_mouse_position();
        let middle = (screen.0 as f32 / 2.0, screen.1 as f32 / 2.0);
        if wheel != 0.0 {
            self.camera.step_zoom(wheel > 0.0, (mouse.x, mouse.y), screen);
        } else if rl.is_key_pressed(KEY_EQUAL) || rl.is_key_pressed(KEY_KP_ADD) {
            self.camera.step_zoom(true, middle, screen);
        } else if rl.is_key_pressed(KEY_MINUS) || rl.is_key_pressed(KEY_KP_SUBTRACT) {
            self.camera.step_zoom(false, middle, screen);
        }
    }

    fn use_mouse(&mut self, rl: &mut RaylibHandle, screen: (i32, i32)) {
        let left = MouseButton::MOUSE_BUTTON_LEFT;
        let mouse = rl.get_mouse_position();
        let tile = self.camera.tile_at((mouse.x, mouse.y), screen);
        let on_map = self.city.tile(tile).is_some();
        self.mouse = (mouse.x as i32, mouse.y as i32);
        let on_panel = self.mouse.0 >= screen.0 - panel::WIDTH && self.mouse.1 < BAR + self.panel_height;
        let on_bar = self.mouse.1 < BAR || on_panel;
        self.hover = (on_map && !on_bar && rl.is_cursor_on_screen()).then_some(tile);

        if rl.is_mouse_button_pressed(left) {
            match self.tool {
                Tool::Road | Tool::Bulldoze | Tool::Zone(_) => self.drag = self.hover,
                Tool::Build => {
                    if let Some(command) = self.building_to_place()
                        && self.order(command).is_ok()
                    {
                        // A fresh variation each time, so streets do not repeat.
                        self.seed = noise_hash(tile.x, tile.y, self.seed) % VARIATIONS;
                    }
                }
                _ => {}
            }
        }
        if self.tool == Tool::Trees
            && rl.is_mouse_button_down(left)
            && let Some(p) = self.hover
        {
            let _ = self.order(Command::Trees(p));
        }
        if rl.is_mouse_button_released(left) {
            self.finish_drag();
        }
    }

    /// What the current dragging tool does to one tile.
    fn stroke(&self, p: Pos) -> Command {
        match self.tool {
            Tool::Road => Command::Road(p),
            Tool::Zone(purpose) => Command::Zone(p, purpose),
            _ => Command::Bulldoze(p),
        }
    }

    fn finish_drag(&mut self) {
        for p in self.dragged_tiles() {
            // Tiles that cannot change are simply skipped.
            if self.order(self.stroke(p)) == Err(Refused::TooExpensive) {
                break;
            }
        }
        self.drag = None;
    }

    fn building_to_place(&self) -> Option<Command> {
        let origin = self.hover?;
        self.chosen_building(origin).map(Command::Build)
    }

    fn chosen_building(&self, origin: Pos) -> Option<Building> {
        let key = self.placeable.get(self.chosen)?;
        let design = self.designs.iter().find(|d| d.recipe == *key)?;
        Some(Building {
            recipe: key.clone(),
            origin,
            size: design.size,
            seed: self.seed,
            purpose: design.purpose,
            level: design.level,
        })
    }

    /// The tiles the current drag covers: an L for roads, a rectangle for the bulldozer.
    fn dragged_tiles(&self) -> Vec<Pos> {
        let (Some(from), Some(to)) = (self.drag, self.hover) else { return Vec::new() };
        let span = |a: i32, b: i32| a.min(b)..=a.max(b);
        if self.tool == Tool::Road {
            let long_x = (to.x - from.x).abs() >= (to.y - from.y).abs();
            let corner = if long_x { Pos::new(to.x, from.y) } else { Pos::new(from.x, to.y) };
            let leg = |a: Pos, b: Pos| {
                span(a.y, b.y).flat_map(move |y| span(a.x, b.x).map(move |x| Pos::new(x, y)))
            };
            let mut tiles: Vec<Pos> = leg(from, corner).collect();
            tiles.extend(leg(corner, to).filter(|p| *p != corner));
            tiles
        } else {
            let size = ((to.x - from.x).abs() + 1, (to.y - from.y).abs() + 1);
            footprint(Pos::new(from.x.min(to.x), from.y.min(to.y)), size).collect()
        }
    }

    // ---- Drawing ----

    /// Decides everything that is on screen.
    pub fn frame(&mut self, rl: &mut RaylibHandle, thread: &RaylibThread, screen: (i32, i32)) -> Vec<Item> {
        let mut items = Vec::new();
        // Taken out while drawing, so sprites can be added while the rest is read.
        let mut atlas = std::mem::take(&mut self.atlas);
        let mut art = Art { rl, thread, atlas: &mut atlas };
        if art.atlas.is_empty() {
            let shown = if self.preview {
                let all = |k: &String| (0..8).map(|n| (k.clone(), self.seed + n)).collect::<Vec<_>>();
                self.menu.iter().flat_map(all).collect()
            } else {
                self.city.buildings().map(|b| (b.recipe.clone(), b.seed)).collect::<Vec<_>>()
            };
            let recipes = &self.library.recipes;
            art.atlas.prepare(art.rl, thread, self.style(), recipes, shown.into_iter());
        }
        if self.preview {
            self.draw_preview(&mut art, screen, &mut items);
        } else {
            self.draw_map(&mut art, screen, &mut items);
            self.draw_tool(&mut art, screen, &mut items);
            self.draw_changes(screen, &mut items);
        }
        // On a small window the map matters more.
        let show = self.statistics && !self.preview && screen.0 >= 2 * panel::WIDTH;
        self.panel_height = if show {
            let (city, stats, style) = (&self.city, &self.stats, self.style());
            let panel = Panel { city, stats, style, mouse: self.mouse, right: screen.0, top: BAR };
            panel.draw(rl, &mut items)
        } else {
            0
        };
        self.draw_bar(rl, screen, &mut items);
        if self.help {
            self.draw_help(screen, &mut items);
        }
        self.atlas = atlas;
        items
    }

    fn draw_map(&self, art: &mut Art, screen: (i32, i32), items: &mut Vec<Item>) {
        let (style, zoom) = (self.style(), self.camera.zoom());
        let frame = (self.clock * 1.5) as u32 % 4;
        let (last_x, last_y) = (self.city.width() - 1, self.city.height() - 1);
        let traffic = self.traffic.sights(&self.city);
        for p in footprint(Pos::new(0, 0), (self.city.width(), self.city.height())) {
            let (x, y) = self.camera.to_screen(p, screen);
            // Tall buildings reach up into view from well below the screen.
            let reach = |pixels: f32| (pixels * zoom) as i32;
            if x < -reach(32.0)
                || x > screen.0 + reach(32.0)
                || y < -reach(60.0)
                || y > screen.1 + reach(330.0)
            {
                continue;
            }
            let mut put = |slot, tint| items.push(Item::Sprite { slot, x, y, zoom, tint });
            let tile = self.city.tile(p).expect("inside the map");
            let roll = noise_hash(p.x, p.y, 0);
            let see_through = Color::new(255, 255, 255, 70);
            let grass = Key::Grass(roll % 8);
            match (tile.cover, tile.ground) {
                (Cover::Empty, Ground::Grass) => put(art.tile(style, grass), Color::WHITE),
                (Cover::Trees, _) => {
                    let trees = art.tile(style, Key::Trees(roll % VARIATIONS));
                    if self.transparent {
                        put(art.tile(style, grass), Color::WHITE);
                        put(trees, see_through);
                    } else {
                        put(trees, Color::WHITE);
                    }
                }
                (Cover::Empty, Ground::Water) => {
                    put(art.tile(style, self.water(p, frame)), Color::WHITE);
                }
                (Cover::Road, _) => {
                    let bridge = bridge_at(&self.city, p);
                    if let Some(tile) = bridge {
                        put(art.tile(style, self.water(p, frame)), Color::WHITE);
                        put(art.tile(style, Key::Bridge(tile, false)), Color::WHITE);
                    } else {
                        put(art.tile(style, Key::Road(self.city.road_mask(p), roll % 4)), Color::WHITE);
                    }
                    for sight in traffic.get(&(p.x, p.y)).into_iter().flatten() {
                        let (x, y) = self.camera.point_to_screen(sight.at, sight.up, screen);
                        let slot = art.tile(style, Key::Vehicle(sight.kind, sight.facing));
                        let tint = Color::new(255, 255, 255, sight.alpha);
                        items.push(Item::Sprite { slot, x, y, zoom, tint });
                    }
                    if let Some(tile) = bridge {
                        let slot = art.tile(style, Key::Bridge(tile, true));
                        items.push(Item::Sprite { slot, x, y, zoom, tint: Color::WHITE });
                    }
                }
                (Cover::Building(id), _) => {
                    let b = self.city.building(id).expect("tiles point at standing buildings");
                    let slices = self.slices(art, &b.recipe, b.size, b.seed);
                    let here = (p.x - b.origin.x, p.y - b.origin.y);
                    let slice = slices.iter().find(|s| (s.x, s.y) == here).expect("covers its lot");
                    if self.transparent {
                        put(art.tile(style, grass), Color::WHITE);
                        put(slice.slot, see_through);
                    } else {
                        put(slice.slot, Color::WHITE);
                    }
                }
            }
            let mut put = |slot, tint| items.push(Item::Sprite { slot, x, y, zoom, tint });
            if let (Some(zone), Cover::Empty | Cover::Trees) = (tile.zone, tile.cover) {
                put(art.tile(style, Key::Marker), faded(zone_color(style, zone), 210));
            }
            let open_water = tile.ground == Ground::Water;
            for (side, at_edge) in [(Edge::East, p.x == last_x), (Edge::South, p.y == last_y)] {
                if at_edge {
                    put(art.tile(style, Key::Edge(side, open_water)), Color::WHITE);
                }
            }
        }
    }

    fn water(&self, p: Pos, frame: u32) -> Key {
        let land = |x, y| self.city.tile(Pos::new(x, y)).is_some_and(|t| t.ground == Ground::Grass);
        Key::Water(land(p.x, p.y - 1), land(p.x - 1, p.y), frame, self.city.is_road(p))
    }

    /// Sprites of a building, or of a plain box when its recipe is gone or no longer fits its lot.
    fn slices(&self, art: &mut Art, key: &str, size: (i32, i32), seed: u32) -> Vec<Slice> {
        let style = self.style();
        match self.library.recipes.get(key).filter(|r| (r.size[0], r.size[1]) == size) {
            Some(recipe) => art.building(style, key, recipe, seed),
            None => {
                let (w, d) = (size.0 * 32 - 8, size.1 * 32 - 8);
                let text = format!(
                    "name = \"Missing\"\nzone = \"civic\"\nsize = [{}, {}]\nground = \"earth\"\n\
                     [[part]]\nshape = \"box\"\nat = [4, 4]\nsize = [{w}, {d}]\nheight = 8\n\
                     material = \"wood\"",
                    size.0, size.1
                );
                let recipe = Recipe::parse(&text).expect("a valid placeholder");
                art.building(style, &format!("missing {}x{}", size.0, size.1), &recipe, 0)
            }
        }
    }

    fn draw_tool(&self, art: &mut Art, screen: (i32, i32), items: &mut Vec<Item>) {
        let Some(hover) = self.hover else { return };
        let (style, zoom) = (self.style(), self.camera.zoom());
        let (good, bad) = (color(style.interface.accent), color(style.interface.warning));
        let marker = art.tile(style, Key::Marker);
        let mut mark = |p: Pos, tint: Color| {
            let (x, y) = self.camera.to_screen(p, screen);
            items.push(Item::Sprite { slot: marker, x, y, zoom, tint });
        };
        match self.tool {
            Tool::None => mark(hover, Color::WHITE),
            Tool::Trees => {
                let works = self.city.check(&Command::Trees(hover)).is_ok();
                mark(hover, if works { good } else { bad });
            }
            Tool::Road | Tool::Bulldoze | Tool::Zone(_) => {
                let tiles = if self.drag.is_some() { self.dragged_tiles() } else { vec![hover] };
                let tint = match self.tool {
                    Tool::Zone(zone) => color(zone_color(style, zone)),
                    Tool::Road => good,
                    _ => bad,
                };
                for p in tiles {
                    let already = self.tool == Tool::Road && self.city.is_road(p);
                    let works = already || self.city.check(&self.stroke(p)).is_ok();
                    match (works, self.tool) {
                        (true, _) | (_, Tool::Bulldoze) => mark(p, tint),
                        // Zoning an area with roads in it is normal, not a mistake.
                        (false, Tool::Zone(_)) => mark(p, Color::new(255, 255, 255, 60)),
                        (false, _) => mark(p, bad),
                    }
                }
            }
            Tool::Build => {
                let Some(command) = self.building_to_place() else { return };
                let works = self.city.check(&command).is_ok();
                let Command::Build(Building { recipe, origin, size, seed, .. }) = command else { return };
                for p in footprint(origin, size) {
                    mark(p, if works { good } else { bad });
                }
                let tint =
                    if works { Color::new(255, 255, 255, 190) } else { Color::new(255, 110, 110, 130) };
                for s in self.slices(art, &recipe, size, seed) {
                    let (x, y) = self.camera.to_screen(Pos::new(origin.x + s.x, origin.y + s.y), screen);
                    items.push(Item::Sprite { slot: s.slot, x, y, zoom, tint });
                }
            }
        }
    }

    /// Every recipe in many variations, one recipe per row.
    fn draw_preview(&mut self, art: &mut Art, screen: (i32, i32), items: &mut Vec<Item>) {
        let zoom = self.camera.zoom().clamp(1.0, 2.0);
        let scaled = |v: i32| (v as f32 * zoom) as i32;
        let interface = self.style().interface.clone();
        let mut y = BAR + 16 - self.scroll;

        for problem in &self.library.problems {
            for text in wrap(problem, (screen.0 - 48) as usize / 12) {
                items.push(Item::Text { text, x: 24, y, color: color(interface.warning) });
                y += TEXT + 4;
            }
            y += 12;
        }
        for key in &self.menu {
            let recipe = &self.library.recipes[key];
            let size = (recipe.size[0], recipe.size[1]);
            let step = scaled((size.0 + size.1) * 32 + 12);
            let count = ((screen.0 - 24) / step).clamp(1, VARIATIONS as i32) as u32;
            let row: Vec<Vec<Slice>> =
                (0..count).map(|n| self.slices(art, key, size, self.seed + n)).collect();
            let above = |s: &Slice| -(s.slot.top + (s.x + s.y) * 16);
            let tallest = row.iter().flatten().map(above).max().unwrap_or(0).max(0);

            let label = format!("{}  {}  {}x{}", recipe.name, recipe.zone.name(), size.0, size.1);
            items.push(Item::Text { text: label, x: 24, y, color: color(interface.foreground) });
            y += TEXT + 10 + scaled(tallest);
            for (n, slices) in row.iter().enumerate() {
                let left = 24 + n as i32 * step + scaled(size.1 * 32);
                for s in slices {
                    let (x, y) = (left + scaled((s.x - s.y) * 32), y + scaled((s.x + s.y) * 16));
                    items.push(Item::Sprite { slot: s.slot, x, y, zoom, tint: Color::WHITE });
                }
            }
            y += scaled((size.0 + size.1) * 16) + 28;
        }
        self.preview_height = y + self.scroll;
    }

    /// "+6" rising from every new building, in the color of its zone.
    fn draw_changes(&self, screen: (i32, i32), items: &mut Vec<Item>) {
        let style = self.style();
        for (change, since) in &self.changes {
            let age = ((self.clock - since) / CHANGE_SHOWN).clamp(0.0, 1.0) as f32;
            let (x, y) = self.camera.to_screen(change.at, screen);
            let y = y - (30.0 + 40.0 * age) as i32;
            let alpha = (255.0 * (1.0 - age * age)) as u8;
            let sign = if change.people > 0 { "+" } else { "" };
            let text = format!("{sign}{}", change.people);
            let interface = &style.interface;
            let tint = if change.people < 0 { interface.warning } else { zone_color(style, change.purpose) };
            // A dark copy behind keeps it readable on any roof.
            let shadow = faded(interface.background, alpha);
            items.push(Item::Text { text: text.clone(), x: x - 10, y: y + 2, color: shadow });
            items.push(Item::Text { text, x: x - 12, y, color: faded(tint, alpha) });
        }
    }

    fn draw_bar(&self, rl: &RaylibHandle, screen: (i32, i32), items: &mut Vec<Item>) {
        let style = self.style();
        let interface = &style.interface;
        let (width, height) = (screen.0, BAR);
        items.push(Item::Fill { x: 0, y: 0, width, height, color: faded(interface.background, 235) });
        let y = (BAR - TEXT) / 2 + 1;

        // From the right edge inwards, most important first. What does not fit is left out.
        let mut right = screen.0 - 12;
        let mut left = 12;
        if !self.preview {
            for (zone, demand) in [Use::Industrial, Use::Commercial, Use::Residential]
                .into_iter()
                .zip(self.stats.demand.iter().rev())
            {
                right -= 8;
                let length = ((demand.abs() * 12.0).round() as i32).max(1);
                let top = if *demand > 0.0 { BAR / 2 - length } else { BAR / 2 };
                let tint = color(zone_color(style, zone));
                items.push(Item::Fill { x: right, y: top, width: 6, height: length, color: tint });
            }
            right -= 18;
        }

        let (tool, detail) = self.describe_tool();
        items.push(Item::Text { text: tool.clone(), x: left, y, color: color(interface.accent) });
        left += rl.measure_text(&tool, TEXT) + 16;
        items.push(Item::Text { text: detail.clone(), x: left, y, color: color(interface.foreground) });
        left += rl.measure_text(&detail, TEXT) + 16;

        let facts = if self.preview {
            vec![(style.name.clone(), interface.muted)]
        } else {
            let funds = self.city.funds();
            let balance = self.stats.income - self.stats.upkeep;
            let day = self.city.day();
            let date = format!("{}, year {}", MONTHS[(day / 30 % 12) as usize], day / 360 + 1);
            let speed = if self.paused { "paused".into() } else { ">".repeat(self.speed) };
            let tint = |amount: i64| if amount < 0 { interface.warning } else { interface.foreground };
            let sign = if balance < 0 { "" } else { "+" };
            vec![
                (money(funds), tint(funds)),
                (format!("{} people", thousands(self.stats.residents)), interface.foreground),
                (speed, if self.paused { interface.accent } else { interface.muted }),
                (date, interface.muted),
                (format!("{sign}{}", thousands(balance)), tint(balance)),
                ("? help".into(), interface.muted),
            ]
        };
        for (text, tint) in facts {
            let x = right - rl.measure_text(&text, TEXT);
            if x < left {
                break;
            }
            items.push(Item::Text { text, x, y, color: color(tint) });
            right = x - 18;
        }

        let message = self.notice.as_ref().map(|(text, _)| text.as_str()).or(self.advice());
        if let Some(text) = message.filter(|_| !self.preview) {
            for (i, text) in wrap(text, (screen.0 - 24).max(120) as usize / 12).into_iter().enumerate() {
                let (width, top) = (rl.measure_text(&text, TEXT) + 24, BAR + i as i32 * 28);
                items.push(Item::Fill {
                    x: 0,
                    y: top,
                    width,
                    height: 28,
                    color: faded(interface.background, 235),
                });
                items.push(Item::Text { text, x: 12, y: top + 4, color: color(interface.foreground) });
            }
        }
    }

    /// The next step for someone who has never played. Quiet once the city is on its way.
    fn advice(&self) -> Option<&'static str> {
        if self.sandbox || self.stats.residents >= 40 {
            return None;
        }
        let (mut roads, mut homes, mut industry, mut shops) = (false, false, false, false);
        for p in footprint(Pos::new(0, 0), (self.city.width(), self.city.height())) {
            let tile = self.city.tile(p)?;
            roads |= tile.cover == Cover::Road;
            homes |= tile.zone == Some(Use::Residential);
            industry |= tile.zone == Some(Use::Industrial);
            shops |= tile.zone == Some(Use::Commercial);
        }
        match (roads, homes, industry, shops) {
            (false, ..) => Some("Press r and drag a road"),
            (_, false, ..) => Some("Press 1 and drag an area for homes beside the road"),
            (_, _, false, _) => Some("People need work: press 3 for industry, not too close to homes"),
            (_, _, _, false) => Some("Press 2 for shops, near the homes"),
            _ => None,
        }
    }

    fn describe_tool(&self) -> (String, String) {
        if self.preview {
            return ("Preview".into(), format!("{} buildings", self.menu.len()));
        }
        let dragged = || {
            let costs = self.dragged_tiles().into_iter().map(|p| self.stroke(p));
            let cost: i64 = costs.filter(|c| self.city.check(c).is_ok()).map(|c| self.city.cost(&c)).sum();
            if self.drag.is_some() { money(cost) } else { String::new() }
        };
        match self.tool {
            Tool::None => ("Omarcity".into(), self.hover.map_or(String::new(), |p| self.describe_tile(p))),
            Tool::Road => ("Road".into(), dragged()),
            Tool::Trees => ("Trees".into(), String::new()),
            Tool::Bulldoze => ("Bulldoze".into(), dragged()),
            Tool::Zone(Use::Residential) => ("Homes".into(), dragged()),
            Tool::Zone(Use::Commercial) => ("Shops".into(), dragged()),
            Tool::Zone(_) => ("Industry".into(), dragged()),
            Tool::Build => {
                let detail = self.chosen_building(Pos::new(0, 0)).map(|b| {
                    let name = self.library.recipes[&b.recipe].name.clone();
                    format!("{name} {}", money(self.city.cost(&Command::Build(b))))
                });
                ("Build".into(), detail.unwrap_or_default())
            }
        }
    }

    fn describe_tile(&self, p: Pos) -> String {
        let Some(tile) = self.city.tile(p) else { return String::new() };
        if let Cover::Building(id) = tile.cover
            && let Some(b) = self.city.building(id)
        {
            let name = self.library.recipes.get(&b.recipe).map_or("Unknown building", |r| &r.name);
            return match b.purpose {
                Use::Residential => format!("{name}, {} people", b.people()),
                Use::Civic => name.into(),
                _ => format!("{name}, {} jobs", b.people()),
            };
        }
        match tile.zone {
            Some(_) if !self.city.has_road(p, (1, 1)) => "Too far from a road".into(),
            Some(Use::Residential) => "Zoned for homes".into(),
            Some(Use::Commercial) => "Zoned for shops".into(),
            Some(_) => "Zoned for industry".into(),
            None => String::new(),
        }
    }

    fn draw_help(&self, screen: (i32, i32), items: &mut Vec<Item>) {
        let interface = &self.style().interface;
        let (line, width) = (TEXT + 8, 540);
        let height = KEYS.len() as i32 * line + 36;
        let (x, y) = ((screen.0 - width) / 2, ((screen.1 - height) / 2).max(BAR));
        let border = color(interface.accent);
        items.push(Item::Fill { x: x - 2, y: y - 2, width: width + 4, height: height + 4, color: border });
        items.push(Item::Fill { x, y, width, height, color: color(interface.background) });
        for (i, (key, what)) in KEYS.iter().enumerate() {
            let y = y + 20 + i as i32 * line;
            items.push(Item::Text { text: key.to_string(), x: x + 24, y, color: color(interface.accent) });
            items.push(Item::Text {
                text: what.to_string(),
                x: x + 124,
                y,
                color: color(interface.foreground),
            });
        }
    }
}

pub fn zone_color(style: &Style, zone: Use) -> Rgb {
    let interface = &style.interface;
    match zone {
        Use::Residential => interface.residential,
        Use::Commercial => interface.commercial,
        Use::Industrial => interface.industrial,
        Use::Civic => interface.foreground,
    }
}

/// 1234567 as 1,234,567.
pub fn thousands(amount: i64) -> String {
    let digits = amount.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    if amount < 0 { format!("-{out}") } else { out }
}

pub fn money(amount: i64) -> String {
    let sign = if amount < 0 { "-" } else { "" };
    format!("{sign}${}", thousands(amount.abs()))
}

/// Breaks text into lines of at most `width` characters, between words where possible.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for line in text.lines() {
        let mut current = String::new();
        for word in line.split(' ') {
            if !current.is_empty() && current.chars().count() + 1 + word.chars().count() > width {
                lines.push(std::mem::take(&mut current));
            } else if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        }
        lines.push(current);
    }
    // Text is drawn through a C library, which cannot take zero bytes.
    lines.into_iter().map(|l| l.replace('\0', "")).collect()
}

/// What is needed to make a sprite on demand.
struct Art<'a> {
    rl: &'a mut RaylibHandle,
    thread: &'a RaylibThread,
    atlas: &'a mut Atlas,
}

impl Art<'_> {
    fn tile(&mut self, style: &Style, key: Key) -> crate::atlas::Slot {
        self.atlas.tile(self.rl, self.thread, style, key)
    }

    fn building(&mut self, style: &Style, key: &str, recipe: &Recipe, seed: u32) -> Vec<Slice> {
        self.atlas.building(self.rl, self.thread, style, key, recipe, seed).to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty(side: i32) -> Game {
        Game::with_city(City::flat(side, side), Library::load(), false)
    }

    fn drag(game: &mut Game, tool: Tool, from: Pos, to: Pos) {
        game.take(tool);
        (game.drag, game.hover) = (Some(from), Some(to));
        game.finish_drag();
    }

    #[test]
    fn dragging_builds_an_l_of_road_and_bulldozes_a_rectangle() {
        let mut game = empty(12);
        // Backwards on purpose: up and to the left.
        drag(&mut game, Tool::Road, Pos::new(9, 6), Pos::new(2, 3));
        let roads =
            |game: &Game| footprint(Pos::new(0, 0), (12, 12)).filter(|p| game.city.is_road(*p)).count();
        assert_eq!(roads(&game), 8 + 3);
        assert_eq!(game.city.road_mask(Pos::new(2, 6)).count_ones(), 2, "the corner connects");
        assert!(game.drag.is_none());

        drag(&mut game, Tool::Bulldoze, Pos::new(5, 7), Pos::new(3, 5));
        assert_eq!(roads(&game), 11 - 3);
    }

    #[test]
    fn letting_go_outside_the_map_does_nothing() {
        let mut game = empty(5);
        game.take(Tool::Road);
        (game.drag, game.hover) = (Some(Pos::new(1, 1)), None);
        game.finish_drag();
        assert!(!game.city.is_road(Pos::new(1, 1)));
    }

    #[test]
    fn every_building_can_be_placed_in_a_sandbox() {
        let mut game = Game::with_city(City::flat(6, 6), Library::load(), true);
        assert_eq!(game.placeable, game.menu);
        game.take(Tool::Build);
        for i in 0..game.placeable.len() {
            game.city = City::flat(6, 6);
            (game.chosen, game.hover) = (i, Some(Pos::new(1, 1)));
            let command = game.building_to_place().unwrap();
            assert_eq!(game.city.apply(command), Ok(()));
        }
    }

    #[test]
    fn a_normal_game_only_places_public_buildings() {
        let game = empty(6);
        assert!(!game.placeable.is_empty() && game.placeable.len() < game.menu.len());
        assert_eq!(game.chosen_building(Pos::new(0, 0)).unwrap().purpose, Use::Civic);
    }

    /// Follows the advice on screen, then waits. This is the first ten minutes of a new player.
    #[test]
    fn following_the_advice_leads_to_a_living_city() {
        let mut game = empty(30);
        assert!(game.advice().unwrap().contains("road"));
        for y in [5, 10, 15] {
            drag(&mut game, Tool::Road, Pos::new(2, y), Pos::new(25, y));
        }
        drag(&mut game, Tool::Road, Pos::new(2, 5), Pos::new(2, 15));
        assert!(game.advice().unwrap().contains("homes"));
        drag(&mut game, Tool::Zone(Use::Residential), Pos::new(3, 6), Pos::new(12, 14));
        assert!(game.advice().unwrap().contains("work"));
        drag(&mut game, Tool::Zone(Use::Industrial), Pos::new(19, 6), Pos::new(25, 9));
        assert!(game.advice().unwrap().contains("shops"));
        drag(&mut game, Tool::Zone(Use::Commercial), Pos::new(13, 6), Pos::new(16, 9));
        assert_eq!(game.advice(), None);
        game.skip_days(360);
        assert!(game.stats.residents > 100, "{:?}", game.stats);
        assert!(game.stats.income > game.stats.upkeep, "{:?}", game.stats);
        assert!(game.city.funds() > 10_000);
    }

    #[test]
    fn running_out_of_money_stops_a_drag_and_says_so() {
        let mut game = empty(12);
        game.city.set_funds(35);
        drag(&mut game, Tool::Road, Pos::new(0, 0), Pos::new(9, 0));
        assert_eq!(game.city.funds(), 5);
        assert!(game.notice.unwrap().0.contains("money"));
    }

    #[test]
    fn numbers_are_readable() {
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(
            (thousands(0), thousands(999), thousands(-1000)),
            ("0".into(), "999".into(), "-1,000".into())
        );
        assert_eq!(money(-42_000), "-$42,000");
    }
}
