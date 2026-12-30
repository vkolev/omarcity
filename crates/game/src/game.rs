//! Tools, keys and everything on screen.

use crate::advice::need;
use crate::atlas::{Atlas, Key, Slice, VARIATIONS};
use crate::boats::{self, Boats};
use crate::camera::Camera;
use crate::canvas::{Item, TEXT, color, faded};
use crate::demo;
use crate::library::{Library, art_facing};
use crate::overview::{Layout, model};
use crate::panel::GOALS;
use crate::settings::Settings;
use crate::speaker::Surroundings;
use crate::store::{self, Plot, Regions};
use crate::title::Page;
use crate::toolbar::Shelf;
use crate::traffic::{Traffic, bridge_at, road_kind, road_tile, volume};
use crate::view::View;
use crate::window::Window;
use omarcity_art::{
    self as art, Edge, FLAME_FRAMES, Recipe, Rgb, STEP, STORM_FRAMES, Slope, Style, in_storm_shadow,
};
use omarcity_sim::{
    Building, Change, City, Command, Cover, Design, Disaster, DisasterKind, Facing, Ground, LOAN_STEP,
    Landmark, MOST_REGIONS, NEIGHBOURS, OBSERVATORY_HEIGHT, Pos, REGION, Refused, Road, STARTING_FUNDS,
    Service, Stats, Use, Wish, footprint, noise_hash, opposite,
};
use omarcity_sound::Sound;
use raylib::prelude::*;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

mod title_screen;
mod windows;

const MAP: i32 = 96;
/// The map of the demo town, which is also the one behind the title screen.
pub const DEMO_SEED: u32 = 4;
/// Height of the bar along the bottom.
const STATUS: i32 = 32;
const KEYS: [(&str, &str); 31] = [
    ("r", "street, again for avenue, highway"),
    ("u", "tunnel, click a slope"),
    ("1", "homes, drag an area"),
    ("2", "shops and offices"),
    ("3", "industry"),
    ("4 to 7", "fire, police, school, hospital"),
    ("8 9 0", "government, culture, parks"),
    ("k", "landmarks"),
    ("n", "public building, again for the next"),
    ("v", "another variation of it"),
    (", .", "turn it left or right"),
    ("h l", "raise or lower land, drag an area"),
    ("t", "plant trees"),
    ("b", "bulldoze, twice to clear a zone"),
    ("esc", "put the tool away, then main menu"),
    ("space", "pause"),
    ("f", "faster, then slow again"),
    ("g", "statistics, G for the next tab"),
    ("m", "map of all your cities"),
    ("[ ]", "lower or raise taxes"),
    ("{ }", "pay back or borrow 1,000"),
    ("wasd", "move, or arrows, or right drag"),
    ("wheel", "zoom, or + and -"),
    ("o", "traffic, pollution, crime, value"),
    ("e", "go to a fire, disaster or broken road"),
    ("x", "see-through buildings"),
    ("q", "sound on or off"),
    ("p", "preview every building"),
    ("y", "next style"),
    ("ctrl s", "save, also done for you"),
    ("super w", "save and quit"),
];
/// Public buildings by the number key that picks them, from 4 to 9 and then 0.
pub const PUBLIC: [Use; 7] = [
    Use::Service(Service::Fire),
    Use::Service(Service::Police),
    Use::Service(Service::School),
    Use::Service(Service::Hospital),
    Use::Government,
    Use::Culture,
    Use::Civic,
];
/// How far the dust around the foot of a tornado reaches, in units.
const STORM_FOOT: f32 = 14.0;
/// Days per second at each speed. A year takes 144, 48 or 16 seconds: long enough to see trouble coming,
/// short enough that a new town grows within the first minute.
const SPEEDS: [f32; 4] = [0.0, 2.5, 7.5, 22.5];
pub const MONTHS: [&str; 12] =
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
/// How fast traffic moves at each speed. Less than the calendar, so it stays pleasant to watch.
const TRAFFIC_SPEEDS: [f32; 4] = [0.0, 1.0, 1.6, 2.4];
const SAVE_EVERY: f64 = 60.0;
/// Seconds that growth floats above the map.
const CHANGE_SHOWN: f64 = 1.8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// The title screen, with the demo town behind it.
    Title,
    /// The city played last, or a new one if there is none.
    Continue,
    /// A new map in a region of its own.
    Fresh,
    /// A free place beside the city played last.
    NextDoor,
    /// A ready-made town. Never saved.
    Demo,
    /// Every building and endless money. Never saved.
    Sandbox,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    None,
    Road(Road),
    Tunnel,
    /// Raises land, or lowers it.
    Land(bool),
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
    /// The other cities.
    regions: Regions,
    /// The page of the title screen, while it is shown.
    title: Option<Page>,
    /// The city that Continue goes back to, as the title screen describes it.
    latest: Option<String>,
    /// The middle of the town behind the title screen, which the camera drifts around.
    drift: (f32, f32),
    /// False while only taking pictures, when nothing may be written.
    keep: bool,
    /// Whether the player wants to leave the game.
    pub quit: bool,
    pub full_screen: bool,
    in_region: bool,
    /// Whether the models on the region screen have to be painted again.
    stale: bool,
    /// The place under the mouse on the region screen.
    pointed: Option<Plot>,
    /// The region on the region screen.
    shown: u32,
    /// The new name while it is being typed.
    renaming: Option<String>,
    next_save: f64,
    /// Index into `SPEEDS`. Pausing keeps it for later.
    speed: usize,
    paused: bool,
    /// Days that should have passed but have not yet.
    owed: f32,
    /// Growth to show on the map for a moment, and when it happened.
    changes: Vec<(Change, f64)>,
    traffic: Traffic,
    boats: Boats,
    /// The most people this city has had, so each goal is celebrated once.
    peak: i64,
    /// Landmarks this city may build, so each is announced once.
    earned: Vec<Landmark>,
    mouse: (i32, i32),
    /// The last one is in front.
    windows: Vec<Window>,
    /// A short message, and when it goes away.
    notice: Option<(String, f64)>,
    style: String,
    pub atlas: Atlas,
    pub camera: Camera,
    pub preview: bool,
    pub transparent: bool,
    pub view: Option<View>,
    pub muted: bool,
    /// What happened since the last frame, for the ears.
    heard: Vec<Sound>,
    help: bool,
    /// Counts up, to visit every trouble in turn.
    shown_fire: usize,
    tool: Tool,
    /// Index into `placeable`.
    chosen: usize,
    seed: u32,
    /// Where the front of the building in hand looks.
    facing: Facing,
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
        let mut game = Self::with_city(City::flat(1, 1), Library::load(), false);
        game.keep = keep;
        let has_region = matches!(start, Start::Title | Start::Continue | Start::Fresh | Start::NextDoor);
        game.regions =
            has_region.then(store::default_folder).flatten().map(Regions::load).unwrap_or_default();
        if start == Start::Continue && game.regions.sites.is_empty() && !game.regions.problems.is_empty() {
            let why = game.regions.problems.join("\n");
            return Err(format!("{why}\nNothing was changed. Start with --new to play a new city."));
        }
        game.begin(start, seed)?;
        if let Some(problem) = game.regions.problems.first().cloned() {
            eprintln!("{}", game.regions.problems.join("\n"));
            game.say(problem);
        }
        Ok(game)
    }

    /// Puts whatever is here away unsaved and starts something else. Changes nothing when it fails.
    fn begin(&mut self, start: Start, seed: u32) -> Result<(), String> {
        let last = if start == Start::Continue { self.regions.take_latest() } else { None };
        let (mut city, path) = match (last, start) {
            (Some(site), _) => (site.city, Some(site.path)),
            (None, Start::Continue | Start::Fresh) => {
                let region = self.regions.fresh().ok_or("There is no room for another region")?;
                self.regions.found(region, (REGION / 2, REGION / 2), MAP, seed)
            }
            (None, Start::NextDoor) => {
                let (region, plot) =
                    self.regions.next_door().ok_or("There is no free place beside your last city")?;
                self.regions.found(region, plot, MAP, seed)
            }
            (None, Start::Demo | Start::Title) => {
                let mut city = City::generate(MAP, MAP, DEMO_SEED);
                demo::town(&self.library, &mut city, Pos::new(MAP / 2, MAP / 2));
                (city, None)
            }
            (None, Start::Sandbox) => {
                let mut city = City::generate(MAP, MAP, seed);
                city.set_funds(1_000_000_000);
                city.grant_landmarks();
                (city, None)
            }
        };
        city.refresh();
        self.city = city;
        self.save_to = path.filter(|_| self.keep);
        self.sandbox = start == Start::Sandbox;
        (self.preview, self.help, self.paused, self.speed) = (false, false, false, 1);
        self.close_region();
        self.arrive();
        self.read_library();
        if start == Start::Title {
            self.title = Some(Page::Menu);
            self.windows.clear();
            self.drift = (self.camera.x, self.camera.y);
            let describe =
                |city: &City| format!("{}, {} people", city.name(), thousands(city.stats().residents));
            self.latest = self.regions.latest().map(|site| describe(&site.city));
        } else {
            self.leave_title();
        }
        Ok(())
    }

    /// The city behind the title screen is only for show. A real one starts with its statistics.
    fn leave_title(&mut self) {
        if self.title.take().is_some() && self.statistics().is_none() {
            self.windows.push(Self::new_statistics());
        }
    }

    /// Saves this city, puts it back among the others and shows the title screen.
    fn go_to_title(&mut self) {
        if let Err(why) = self.save() {
            self.tell(why);
            return;
        }
        if let (Some(path), Some(left), false) = (&self.save_to, self.city.plot(), is_untouched(&self.city)) {
            self.regions.put_back(path.clone(), left, self.city.clone());
        }
        self.begin(Start::Title, DEMO_SEED).expect("the demo town needs no free place");
    }

    fn with_city(mut city: City, library: Library, sandbox: bool) -> Self {
        if sandbox {
            city.grant_landmarks();
        }
        city.refresh();
        let mut game = Self {
            stats: city.stats(),
            city,
            library,
            menu: Vec::new(),
            placeable: Vec::new(),
            designs: Vec::new(),
            sandbox,
            save_to: None,
            regions: Regions::default(),
            title: None,
            latest: None,
            drift: (0.0, 0.0),
            keep: false,
            quit: false,
            full_screen: false,
            in_region: false,
            stale: false,
            pointed: None,
            shown: 1,
            renaming: None,
            next_save: SAVE_EVERY,
            speed: 1,
            paused: false,
            owed: 0.0,
            changes: Vec::new(),
            traffic: Traffic::default(),
            boats: Boats::default(),
            peak: 0,
            earned: Vec::new(),
            mouse: (-1, -1),
            windows: vec![Self::new_statistics()],
            notice: None,
            style: "classic".into(),
            atlas: Atlas::default(),
            camera: Camera::looking_at(Pos::new(0, 0)),
            preview: false,
            transparent: false,
            view: None,
            muted: false,
            heard: Vec::new(),
            help: false,
            shown_fire: 0,
            tool: Tool::None,
            chosen: 0,
            seed: 0,
            facing: Facing::South,
            hover: None,
            drag: None,
            scroll: 0,
            preview_height: 0,
            clock: 0.0,
            next_check: 0.0,
        };
        game.arrive();
        game.read_library();
        game
    }

    /// Forgets everything about the previous city and looks at this one.
    fn arrive(&mut self) {
        // Look at the middle of town, or of the map when there is no town yet.
        let homes = self.city.building_count() as i32;
        let total = self.city.buildings().fold((0, 0), |t, b| (t.0 + b.origin.x, t.1 + b.origin.y));
        let middle = match homes {
            0 => Pos::new(self.city.width() / 2, self.city.height() / 2),
            _ => Pos::new(total.0 / homes, total.1 / homes),
        };
        let zoom = self.camera.zoom();
        self.camera = Camera::looking_at(middle);
        self.camera.set_zoom(zoom);
        self.regions.introduce(&mut self.city);
        self.stats = self.city.stats();
        let best = self.city.history().iter().map(|m| m.residents).max().unwrap_or(0);
        self.peak = best.max(self.stats.residents);
        self.earned = Landmark::ALL.into_iter().filter(|l| l.wish(&self.stats).is_none()).collect();
        self.traffic = Traffic::default();
        self.boats = Boats::default();
        self.changes.clear();
        self.owed = 0.0;
        (self.tool, self.drag, self.hover) = (Tool::None, None, None);
        self.close_all_but_statistics();
        self.next_save = self.clock + SAVE_EVERY;
    }

    pub fn open_region(&mut self) {
        if self.city.plot().is_none() && self.title.is_none() {
            self.tell("Demo and sandbox cities have no neighbours".into());
            return;
        }
        (self.in_region, self.stale, self.preview, self.help) = (true, true, false, false);
        self.drag = None;
        self.pointed = None;
        self.shown = match self.city.plot() {
            Some(_) => self.city.region(),
            None => self.regions.latest().map_or(1, |site| site.region()),
        };
    }

    /// Regions with a city, then one without, to start afresh in. The city being played counts too.
    fn region_numbers(&self) -> Vec<u32> {
        let mut numbers = self.regions.numbers();
        if self.city.plot().is_some() {
            numbers.push(self.city.region());
        }
        numbers.sort_unstable();
        numbers.dedup();
        if let Some(empty) = (1..=MOST_REGIONS).find(|n| !numbers.contains(n)) {
            numbers.push(empty);
        }
        numbers
    }

    /// Shows the next region on the region screen, or the one before.
    fn next_region(&mut self, step: i32) {
        let numbers = self.region_numbers();
        let now = numbers.iter().position(|n| *n == self.shown).unwrap_or(0) as i32;
        self.shown = numbers[(now + step).rem_euclid(numbers.len() as i32) as usize];
        (self.stale, self.pointed) = (true, None);
    }

    /// Whether a place on the region screen is the city being played.
    fn is_here(&self, plot: Plot) -> bool {
        self.city.plot() == Some(plot) && self.city.region() == self.shown
    }

    /// The city at a place of the region on screen.
    fn city_at(&self, plot: Plot) -> Option<&City> {
        if self.is_here(plot) { Some(&self.city) } else { self.regions.at(self.shown, plot) }
    }

    fn close_region(&mut self) {
        self.in_region = false;
        self.renaming = None;
    }

    /// Puts this city away and goes to another one, founding it if nobody lives there.
    fn travel(&mut self, plot: Plot) {
        self.close_region();
        if self.is_here(plot) {
            return;
        }
        if let Err(why) = self.save() {
            self.tell(why);
            return;
        }
        if let (Some(path), Some(left), false) = (&self.save_to, self.city.plot(), is_untouched(&self.city)) {
            self.regions.put_back(path.clone(), left, self.city.clone());
        }
        let new = self.regions.at(self.shown, plot).is_none();
        let (city, path) = match self.regions.take(self.shown, plot) {
            Some(site) => (site.city, Some(site.path)),
            None => {
                let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as u32);
                self.regions.found(self.shown, plot, MAP, now)
            }
        };
        (self.city, self.save_to) = (city, path);
        self.leave_title();
        self.arrive();
        let welcome = if new { "A new beginning:" } else { "Welcome back to" };
        self.tell(format!("{welcome} {}", self.city.name()));
    }

    fn read_library(&mut self) {
        let chosen = self.placeable.get(self.chosen).cloned();
        self.designs = self.library.designs();
        self.menu = self.library.menu();
        let by_hand = |key: &&String| {
            self.sandbox || self.designs.iter().any(|d| d.recipe == **key && d.purpose.is_public())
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

    /// Several tiles of road at once are still one sound.
    fn hear(&mut self, sound: Sound) {
        if !self.heard.contains(&sound) {
            self.heard.push(sound);
        }
    }

    /// What to play now.
    pub fn listen(&mut self) -> Vec<Sound> {
        let mut heard = std::mem::take(&mut self.heard);
        // Fires and growth in the town behind the title screen are not the player's.
        if self.title.is_some() {
            heard.retain(|sound| *sound == Sound::Click);
        }
        heard
    }

    /// How loud everything around the middle of the screen is.
    pub fn surroundings(&self, screen: (i32, i32)) -> Surroundings {
        if self.in_region || self.preview {
            return Default::default();
        }
        let (mut shown, mut traffic, mut green, mut water, mut industry) = (0.0f32, 0.0, 0.0, 0.0, 0.0);
        let margin = (32.0 * self.camera.zoom()) as i32;
        for p in footprint(Pos::new(0, 0), (self.city.width(), self.city.height())) {
            let (x, y) = self.camera.to_screen(p, screen);
            if x < -margin || y < -margin || x > screen.0 + margin || y > screen.1 {
                continue;
            }
            shown += 1.0;
            let tile = self.city.tile(p).expect("inside the map");
            match (tile.cover, tile.ground) {
                (Cover::Road(_), _) => traffic += volume(&self.city, p).min(2.5),
                (Cover::Building(id), _) => {
                    let purpose = self.city.building(id).map(|b| b.purpose);
                    industry += f32::from(purpose == Some(Use::Industrial));
                    green += 0.5 * f32::from(purpose == Some(Use::Civic));
                }
                (Cover::Trees, _) => green += 1.0,
                (Cover::Empty, Ground::Water) => water += 1.0,
                (Cover::Empty, Ground::Grass) => green += 0.3,
            }
        }
        // A share of the view that is enough to be heard at full strength.
        let part = |amount: f32, enough: f32| (amount / shown.max(1.0) / enough).min(1.0).sqrt();
        // From far above everything is quieter.
        let near = [0.6, 0.8, 1.0][(self.camera.zoom() as usize).min(2)];
        let moves = f32::from(!self.paused && !self.help);
        let traffic = part(traffic, 0.25);
        let raging = self.city.disaster().filter(|d| d.is_raging());
        let flood = raging.is_some_and(|d| d.kind == DisasterKind::Flood);
        let storm = raging.filter(|d| d.kind == DisasterKind::Tornado).map_or(0.0, |d| {
            let (x, y) = d.path(d.days as f32 + self.owed.clamp(0.0, 1.0));
            let (x, y) = self.camera.point_to_screen((x * 32.0, y * 32.0), 0.0, screen);
            let away = ((x - screen.0 / 2) as f32).hypot((y - screen.1 / 2) as f32) / self.camera.zoom();
            // Never silent, wherever one looks.
            0.3 + 0.7 / (1.0 + (away / 500.0).powi(2))
        });
        // Birds hide from a storm, and are hard to hear beside a busy road.
        let birds = part(green, 0.4) * (1.0 - 0.5 * traffic) * (1.0 - storm);
        // The town behind the title screen stays in the background.
        let quiet = if self.title.is_some() { 0.5 } else { 1.0 };
        [
            0.55 * traffic * near * moves,
            // The clearest of them, so it needs the least.
            0.32 * birds * near,
            0.5 * part(water, 0.35).max(if flood { 0.9 } else { 0.0 }) * near,
            0.45 * part(industry, 0.12) * near * moves,
            storm * moves,
        ]
        .map(|loudness| loudness * quiet)
    }

    /// What happens in the town behind the title screen is not news.
    fn tell(&mut self, message: String) {
        if self.title.is_none() {
            self.say(message);
        }
    }

    fn say(&mut self, message: String) {
        self.notice = Some((message, self.clock + 4.0));
    }

    /// Lets days pass without a window, for pictures.
    pub fn skip_days(&mut self, days: u32) {
        for _ in 0..days {
            self.pass_day();
        }
        self.city.refresh();
        // Pictures show the growth of the last few days only.
        let old = self.changes.len().saturating_sub(5);
        self.changes.drain(..old);
        // Let the streets fill up.
        self.stats = self.city.stats();
        (0..600).for_each(|_| self.traffic.update(&self.city, &self.stats, 0.05));
        (0..1000).for_each(|_| self.boats.update(&self.city, &self.stats, 0.1));
        self.stats = self.city.stats();
    }

    /// Saves if this city is meant to be kept.
    pub fn save(&mut self) -> Result<bool, String> {
        self.next_save = self.clock + SAVE_EVERY;
        match &self.save_to {
            // Looking at an empty place is not founding a city.
            Some(_) if is_untouched(&self.city) => Ok(false),
            Some(path) => store::save(path, &self.city).map(|()| true),
            None => Ok(false),
        }
    }

    fn save_and_tell(&mut self, always: bool) {
        match self.save() {
            Ok(true) if always => self.tell("Saved".into()),
            Ok(false) if always && self.save_to.is_some() => {
                self.tell("Nothing is built yet, so there is nothing to save".into())
            }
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

    /// What is remembered for the next start.
    pub fn settings(&self) -> Settings {
        Settings { style: self.style.clone(), muted: self.muted, full_screen: self.full_screen }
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
        if let Some(page) = self.title.filter(|_| !self.preview && !self.in_region) {
            self.update_title(rl, page, screen);
            return;
        }

        if self.renaming.is_some() {
            self.type_name(rl);
            return;
        }
        // Follow the letters on the keyboard, not their positions, so every layout works.
        while let Some(letter) = rl.get_char_pressed() {
            // The region and the preview opened from the title screen, where there is no city to change.
            if self.title.is_some() && !matches!(letter, 'm' | 'p' | 'y' | ',' | '.') {
                continue;
            }
            match letter {
                'r' if self.in_region => self.renaming = Some(self.city.name().into()),
                'm' if self.in_region => self.close_region(),
                '.' if self.in_region => self.next_region(1),
                ',' if self.in_region => self.next_region(-1),
                'm' => self.open_region(),
                'r' => self.take(Tool::Road(self.next_road())),
                'u' => self.take(Tool::Tunnel),
                'h' => self.take(Tool::Land(true)),
                'l' => self.take(Tool::Land(false)),
                't' => self.take(Tool::Trees),
                'b' => self.take(Tool::Bulldoze),
                'k' => self.open_shelf(Shelf::Landmarks, screen),
                'n' if self.tool == Tool::Build => self.choose(1),
                'n' => self.take(Tool::Build),
                'v' => self.seed = (self.seed + 1) % VARIATIONS,
                '.' => self.facing = self.facing.turned(1),
                ',' => self.facing = self.facing.turned(-1),
                '1' => self.take(Tool::Zone(Use::Residential)),
                '2' => self.take(Tool::Zone(Use::Commercial)),
                '3' => self.take(Tool::Zone(Use::Industrial)),
                '4'..='9' => self.take_public(PUBLIC[letter as usize - '4' as usize]),
                '0' => self.take_public(Use::Civic),
                ' ' => self.paused = !self.paused,
                'f' => self.faster(),
                'g' => self.toggle_statistics(),
                'G' => self.next_tab(),
                '[' => self.change_tax(-1),
                ']' => self.change_tax(1),
                '{' => self.change_loan(-1),
                '}' => self.change_loan(1),
                'o' => self.next_view(),
                'e' => self.go_to_fire(),
                'x' => self.transparent = !self.transparent,
                'q' => self.muted = !self.muted,
                'p' => {
                    self.close_region();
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
        if rl.is_key_pressed(KEY_TAB) && self.title.is_none() {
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
            } else if self.in_region {
                self.close_region();
            } else if self.preview {
                self.preview = false;
            } else if self.tool != Tool::None {
                self.tool = Tool::None;
            } else if !self.close_front() && self.title.is_none() {
                self.go_to_title();
                return;
            }
        }

        let mut wheel = rl.get_mouse_wheel_move();
        let mouse = rl.get_mouse_position();
        self.mouse = if rl.is_cursor_on_screen() { (mouse.x as i32, mouse.y as i32) } else { (-1, -1) };
        let down = rl.is_mouse_button_down(MouseButton::MOUSE_BUTTON_LEFT);
        let mut clicked = rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT);
        self.move_windows(down);
        if wheel != 0.0 && self.scroll_window(wheel > 0.0, screen) {
            wheel = 0.0;
        }
        if clicked && self.click(screen) {
            clicked = false;
        }
        if self.preview {
            let page = if rl.is_key_down(KEY_DOWN) || rl.is_key_down(KEY_S) { 14 } else { 0 }
                - if rl.is_key_down(KEY_UP) || rl.is_key_down(KEY_W) { 14 } else { 0 };
            let most = (self.preview_height + STATUS - screen.1).max(0);
            self.scroll = (self.scroll + page - (wheel * 90.0) as i32).clamp(0, most);
            self.hover = None;
            return;
        }
        if self.in_region {
            self.hover = None;
            let free = !self.on_interface(screen);
            self.pointed = self.layout(screen).plot_at((mouse.x, mouse.y)).filter(|_| free);
            if let Some(plot) = self.pointed
                && clicked
            {
                self.travel(plot);
            }
            return;
        }
        self.move_camera(rl, wheel, screen);
        self.use_mouse(rl, clicked, screen);
    }

    fn type_name(&mut self, rl: &mut RaylibHandle) {
        use KeyboardKey::*;
        let Some(mut name) = self.renaming.take() else { return };
        while let Some(letter) = rl.get_char_pressed() {
            name.push(letter);
        }
        if rl.is_key_pressed(KEY_BACKSPACE) || rl.is_key_pressed_repeat(KEY_BACKSPACE) {
            name.pop();
        }
        if rl.is_key_pressed(KEY_ESCAPE) {
            return;
        }
        if rl.is_key_pressed(KEY_ENTER) || rl.is_key_pressed(KEY_KP_ENTER) {
            if self.city.rename(&name) {
                self.save_and_tell(false);
                return;
            }
            self.tell("A name has 1 to 20 letters".into());
        }
        self.renaming = Some(name);
    }

    fn pass_time(&mut self, seconds: f32) {
        if !self.paused && !self.preview && !self.help && !self.in_region {
            self.owed += seconds.min(0.1) * SPEEDS[self.speed];
            let shown = seconds.min(0.1) * TRAFFIC_SPEEDS[self.speed];
            self.traffic.update(&self.city, &self.stats, shown);
            self.boats.update(&self.city, &self.stats, shown);
        }
        while self.owed >= 1.0 {
            self.owed -= 1.0;
            self.pass_day();
        }
        // The player may have built something since.
        self.city.refresh();
        self.stats = self.city.stats();
        self.changes.retain(|(_, since)| self.clock - since < CHANGE_SHOWN);
        let people = self.stats.residents;
        if let Some((goal, meaning)) = GOALS.iter().rfind(|(g, _)| self.peak < *g && *g <= people) {
            self.tell(format!("{} people! {meaning}", thousands(*goal)));
            self.hear(Sound::Goal);
        }
        self.peak = self.peak.max(people);
        self.announce_landmarks();
    }

    fn announce_landmarks(&mut self) {
        for landmark in Landmark::ALL {
            if !self.earned.contains(&landmark) && landmark.wish(&self.stats).is_none() {
                self.earned.push(landmark);
                if !self.sandbox {
                    self.tell(format!("You earned a landmark: {}! Press k", landmark_name(landmark)));
                    self.hear(Sound::Goal);
                }
            }
        }
    }

    /// Streets first, and one size larger each time the key is pressed again.
    fn next_road(&self) -> Road {
        match self.tool {
            Tool::Road(road) => Road::ALL[(road as usize + 1) % Road::ALL.len()],
            _ => Road::Street,
        }
    }

    /// Lets one day pass, and tells about fires.
    fn pass_day(&mut self) {
        let before: Vec<Pos> = self.city.fires().iter().map(|f| f.at).collect();
        let disaster = self.city.disaster().copied();
        let news = self.city.tick(&self.designs);
        let lost = news.iter().any(|c| c.people < 0 && before.contains(&c.at));
        let new = self.city.fires().iter().map(|f| f.at).find(|at| !before.contains(at));
        if let Some(at) = new {
            let what = match self.building_at(at).map(|b| b.purpose) {
                Some(Use::Residential) => "A home",
                Some(Use::Industrial) => "A factory",
                _ => "A shop",
            };
            let help = match self.city.is_served(at, Service::Fire) {
                true => "Firefighters are on their way",
                false => "No fire station reaches it",
            };
            self.tell(format!("{what} is on fire! {help}. Press e to look"));
            self.hear(Sound::Fire);
        } else if lost {
            self.tell("A building burned down".into());
        }
        self.tell_about_disaster(disaster);
        self.changes.extend(news.into_iter().map(|change| (change, self.clock)));
    }

    /// Tells when a disaster is coming, begins or is over. `before` is how things were a day ago.
    fn tell_about_disaster(&mut self, before: Option<Disaster>) {
        let now = self.city.disaster().copied();
        match (before, now) {
            (None, Some(d)) => {
                // Time to do something about it.
                self.speed = 1;
                self.tell(format!("Warning: a {} is coming!", disaster_name(d.kind).to_lowercase()));
                self.hear(Sound::Warning);
            }
            (Some(d), None) => {
                let name = disaster_name(d.kind).to_lowercase();
                self.tell(match d.lost {
                    0 => format!("The {name} is over, and nobody lost anything"),
                    n => format!(
                        "The {name} is over. {} people lost a home or job. The state pays {}",
                        thousands(n),
                        money(d.aid())
                    ),
                });
            }
            (Some(old), Some(d)) if !old.is_raging() && d.is_raging() => {
                self.speed = 1;
                self.tell(format!("The {} begins", disaster_name(d.kind).to_lowercase()));
                self.hear(Sound::Disaster);
            }
            _ => {}
        }
    }

    /// Sends a disaster to a town that is never saved, for trying things out.
    pub fn threaten(&mut self, kind: DisasterKind) -> Result<(), String> {
        if self.city.plot().is_some() {
            return Err("--disaster is only for --demo and --sandbox".into());
        }
        match self.city.threaten(kind) {
            true => {
                self.hear(Sound::Warning);
                Ok(())
            }
            false => Err("there is nothing here for it to hit".into()),
        }
    }

    /// Where a disaster is, if it is anywhere in particular.
    fn disaster_place(&self) -> Option<Pos> {
        let d = self.city.disaster()?;
        let (x, y) = match d.kind {
            DisasterKind::Drought => return None,
            DisasterKind::Flood => (d.from.x as f32, d.from.y as f32),
            DisasterKind::Tornado => d.path(d.days as f32),
        };
        let inside = |v: f32, side: i32| (v as i32).clamp(0, side - 1);
        Some(Pos::new(inside(x, self.city.width()), inside(y, self.city.height())))
    }

    pub fn look_at_disaster(&mut self) {
        if let Some(at) = self.disaster_place() {
            self.look_at((at.x, at.y));
        }
    }

    fn change_tax(&mut self, step: i32) {
        self.city.set_tax((self.city.tax() as i32 + step).max(0) as u8);
        let (tax, stats) = (self.city.tax(), self.city.stats());
        let limit = match stats.fair_tax {
            fair if tax > fair => format!(". People only accept {fair}%"),
            _ => String::new(),
        };
        self.tell(format!("Taxes {tax}%, {} a month{limit}", money(stats.income)));
    }

    /// Borrows from the bank, or pays back, one step at a time. The last step may be smaller.
    pub(super) fn change_loan(&mut self, step: i32) {
        let owed = self.city.loan().map_or(0, |loan| loan.owed);
        let command = if step > 0 {
            Command::Borrow(LOAN_STEP.min(self.city.may_borrow().max(1)))
        } else {
            Command::Repay(LOAN_STEP.min(owed.max(1)))
        };
        if self.order(command).is_ok() {
            self.stats = self.city.stats();
            self.tell(match self.city.loan() {
                Some(loan) => format!("Owed {}, {} a month", money(loan.owed), money(loan.payment())),
                None => "The loan is paid back".into(),
            });
        }
    }

    /// Carries out a command and explains the refusals a player could not guess.
    fn order(&mut self, command: Command) -> Result<(), Refused> {
        // Zones are dragged over anything, and simply skip what does not fit.
        let explain = !matches!(command, Command::Zone(..));
        let sound = match command {
            Command::Road(..) | Command::Tunnel(_) => Sound::Road,
            Command::Trees(_) => Sound::Trees,
            Command::Bulldoze(_) => Sound::Bulldoze,
            Command::Zone(..) => Sound::Zone,
            Command::Build(_) => Sound::Build,
            Command::Shape(..) => Sound::Land,
            Command::Borrow(_) | Command::Repay(_) => Sound::Click,
        };
        let result = self.city.apply(command);
        if result.is_ok() {
            self.hear(sound);
        }
        if let Err(refused) = result
            && let Some(why) = reason(refused)
            && (explain || refused == Refused::TooExpensive)
        {
            // Once for each message, not on every frame that the button is held.
            if self.notice.as_ref().is_none_or(|(shown, _)| shown != why) {
                self.hear(Sound::Refused);
            }
            self.tell(why.into());
        }
        result
    }

    fn next_view(&mut self) {
        self.view = View::after(self.view);
    }

    /// Looks at the disaster, then at one fire or broken road after the other.
    fn go_to_fire(&mut self) {
        let fires = self.city.fires().iter().map(|f| f.at);
        let broken = self.city.broken_roads();
        let troubles: Vec<Pos> = self.disaster_place().into_iter().chain(fires).chain(broken).collect();
        if troubles.is_empty() {
            self.tell("All is well".into());
            return;
        }
        let at = troubles[self.shown_fire % troubles.len()];
        self.shown_fire += 1;
        self.look_at((at.x, at.y));
    }

    fn take(&mut self, tool: Tool) {
        self.tool = tool;
        // The window about roads stays open while building them.
        let stays = matches!(tool, Tool::Road(_)) && self.shown_shelf() == Some(Shelf::Roads);
        if tool != Tool::Build && !stays {
            self.close_shelf();
        }
        self.drag = None;
        self.preview = false;
        self.close_region();
    }

    /// Puts a tile in the middle of the screen, for pictures.
    pub fn look_at(&mut self, (x, y): (i32, i32)) {
        let zoom = self.camera.zoom();
        self.camera = Camera::looking_at(Pos::new(x, y));
        self.camera.set_zoom(zoom);
    }

    /// Holds a public building over the middle of the screen, for pictures.
    pub fn hold(&mut self, purpose: Use, screen: (i32, i32)) {
        self.take_public(purpose);
        self.hover = Some(self.tile_under((screen.0 as f32 / 2.0, screen.1 as f32 / 2.0), screen));
    }

    /// Picks a building with this purpose, or the next one if there are several designs.
    fn take_public(&mut self, purpose: Use) {
        self.take(Tool::Build);
        let provides = |key: &String| self.designs.iter().any(|d| d.recipe == *key && d.purpose == purpose);
        let after = (1..=self.placeable.len()).map(|n| (self.chosen + n) % self.placeable.len());
        if let Some(found) = after.into_iter().find(|i| provides(&self.placeable[*i])) {
            self.chosen = found;
        }
        self.turn_to(Shelf::of(purpose));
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

    fn use_mouse(&mut self, rl: &mut RaylibHandle, clicked: bool, screen: (i32, i32)) {
        let left = MouseButton::MOUSE_BUTTON_LEFT;
        let mouse = rl.get_mouse_position();
        let tile = self.tile_under((mouse.x, mouse.y), screen);
        let on_map = self.city.tile(tile).is_some();
        self.hover = (on_map && !self.on_interface(screen)).then_some(tile);

        if clicked {
            match self.tool {
                Tool::Road(_) | Tool::Bulldoze | Tool::Zone(_) | Tool::Land(_) => self.drag = self.hover,
                Tool::None => self.inspect(),
                Tool::Tunnel => {
                    if let Some(p) = self.hover {
                        let _ = self.order(Command::Tunnel(p));
                    }
                }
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
            Tool::Road(road) => Command::Road(road, p),
            Tool::Zone(purpose) => Command::Zone(p, purpose),
            _ => Command::Bulldoze(p),
        }
    }

    /// The area that is dragged, or the one tile under the mouse.
    fn dragged_area(&self) -> Option<(Pos, (i32, i32))> {
        let to = self.hover?;
        let from = self.drag.unwrap_or(to);
        let size = ((to.x - from.x).abs() + 1, (to.y - from.y).abs() + 1);
        Some((Pos::new(from.x.min(to.x), from.y.min(to.y)), size))
    }

    /// How high the ground is at a point of the world, in units. The land goes on beyond the map.
    fn ground_height(&self, x: f32, y: f32) -> f32 {
        let on_map = |v: f32, side: i32| v.clamp(0.0, side as f32 * 32.0 - 0.01);
        let (x, y) = (on_map(x, self.city.width()), on_map(y, self.city.height()));
        let p = Pos::new((x / 32.0) as i32, (y / 32.0) as i32);
        let surface = self.city.surface(p).expect("inside the map");
        Slope(surface).height(x - p.x as f32 * 32.0, y - p.y as f32 * 32.0)
    }

    fn tile_under(&self, point: (f32, f32), screen: (i32, i32)) -> Pos {
        self.camera.tile_at(point, screen, |x, y| self.ground_height(x, y))
    }

    /// Height of the lowest corner of what lies on a tile in steps, and its shape above that.
    fn lie_of(&self, p: Pos) -> (u8, Slope) {
        let corners = self.city.surface(p).unwrap_or_default();
        let low = corners.into_iter().min().unwrap_or(0);
        (low, Slope(corners.map(|h| h - low)))
    }

    /// Where the sprites of a tile go on screen.
    fn place(&self, p: Pos, screen: (i32, i32)) -> (i32, i32) {
        let (x, y) = self.camera.to_screen(p, screen);
        (x, y - (self.lie_of(p).0 as f32 * STEP * self.camera.zoom()) as i32)
    }

    fn finish_drag(&mut self) {
        if let (Tool::Land(up), Some(_), Some((origin, size))) = (self.tool, self.drag, self.dragged_area()) {
            let _ = self.order(Command::Shape(origin, size, up));
            self.drag = None;
            return;
        }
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
        self.building_of(self.placeable.get(self.chosen)?, origin)
    }

    fn building_of(&self, key: &String, origin: Pos) -> Option<Building> {
        let design = self.designs.iter().find(|d| d.recipe == *key)?;
        Some(Building {
            recipe: key.clone(),
            origin,
            size: self.facing.lot(design.front, design.size),
            seed: self.seed,
            purpose: design.purpose,
            level: design.level,
            facing: Some(self.facing),
        })
    }

    /// The tiles the current drag covers: an L for roads, a rectangle for the bulldozer.
    fn dragged_tiles(&self) -> Vec<Pos> {
        let (Some(from), Some(to)) = (self.drag, self.hover) else { return Vec::new() };
        let span = |a: i32, b: i32| a.min(b)..=a.max(b);
        if matches!(self.tool, Tool::Road(_)) {
            let long_x = (to.x - from.x).abs() >= (to.y - from.y).abs();
            let corner = if long_x { Pos::new(to.x, from.y) } else { Pos::new(from.x, to.y) };
            let leg = |a: Pos, b: Pos| {
                span(a.y, b.y).flat_map(move |y| span(a.x, b.x).map(move |x| Pos::new(x, y)))
            };
            let mut tiles: Vec<Pos> = leg(from, corner).collect();
            tiles.extend(leg(corner, to).filter(|p| *p != corner));
            tiles
        } else {
            self.dragged_area().map_or(Vec::new(), |(origin, size)| footprint(origin, size).collect())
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
                let facing = Some(art_facing(self.facing));
                let all = |k: &String| (0..8).map(|n| (k.clone(), self.seed + n, facing)).collect::<Vec<_>>();
                self.menu.iter().flat_map(all).collect()
            } else {
                let id = |b: &Building| (b.recipe.clone(), b.seed, b.facing.map(art_facing));
                self.city.buildings().map(id).collect::<Vec<_>>()
            };
            let recipes = &self.library.recipes;
            art.atlas.prepare(art.rl, thread, self.style(), recipes, shown.into_iter());
        }
        if self.preview {
            self.draw_preview(&mut art, screen, &mut items);
        } else if self.in_region {
            self.draw_region(&mut art, screen, &mut items);
            self.stale = false;
        } else if self.title.is_some() {
            self.draw_map(&mut art, screen, &mut items);
        } else {
            self.draw_map(&mut art, screen, &mut items);
            self.draw_scale(art.rl, screen, &mut items);
            self.draw_neighbours(art.rl, screen, &mut items);
            self.draw_inspected(&mut art, screen, &mut items);
            self.draw_tool(&mut art, screen, &mut items);
            self.draw_changes(screen, &mut items);
        }
        let mut art = Art { rl, thread, atlas: &mut atlas };
        if self.title.is_some() && !self.preview && !self.in_region {
            self.draw_title(&mut art, screen, &mut items);
        } else {
            self.draw_windows(&mut art, screen, &mut items);
            if self.title.is_none() {
                self.draw_buttons(&mut art, screen, &mut items);
            }
            self.draw_status(rl, screen, &mut items);
        }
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
        let boats = self.boats.sights(&self.city);
        let flooded: HashSet<(i32, i32)> = self.city.flooded().iter().map(|p| (p.x, p.y)).collect();
        let raging = self.city.disaster().filter(|d| d.is_raging());
        let is_dry = raging.is_some_and(|d| d.kind == DisasterKind::Drought);
        let green = if is_dry { Color::new(255, 222, 150, 255) } else { Color::WHITE };
        // The place of a tornado in units. It moves on between two days.
        let storm = raging.filter(|d| d.kind == DisasterKind::Tornado).map(|d| {
            let (x, y) = d.path(d.days as f32 + self.owed.clamp(0.0, 1.0));
            (x * 32.0, y * 32.0)
        });
        // Buildings would hide the colours.
        let transparent = self.transparent || self.view.is_some();
        for p in footprint(Pos::new(0, 0), (self.city.width(), self.city.height())) {
            let (low, slope) = self.lie_of(p);
            let (x, y) = self.place(p, screen);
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
            let grass = Key::Grass(roll % 8, slope);
            if let Cover::Road(_) | Cover::Building(_) = tile.cover
                && let Some(walls) = self.foundation(p, low, slope)
            {
                put(art.tile(style, walls), Color::WHITE);
            }
            match (tile.cover, tile.ground) {
                (Cover::Empty, Ground::Grass) => put(art.tile(style, grass.clone()), green),
                (Cover::Trees, _) => {
                    let trees = art.tile(style, Key::Trees(roll % VARIATIONS, slope));
                    if transparent {
                        put(art.tile(style, grass.clone()), Color::WHITE);
                        put(trees, see_through);
                    } else {
                        put(trees, green);
                    }
                }
                (Cover::Empty, Ground::Water) => {
                    put(art.tile(style, self.water(p, frame)), Color::WHITE);
                    self.draw_boats(art, boats.get(&(p.x, p.y)), screen, items);
                }
                (Cover::Road(road), _) => {
                    let (bridge, inward) = (bridge_at(&self.city, p), self.city.inward(p));
                    if let Some(tile) = bridge {
                        put(art.tile(style, self.water(p, frame)), Color::WHITE);
                        self.draw_boats(art, boats.get(&(p.x, p.y)), screen, items);
                        let slot = art.tile(style, Key::Bridge(tile, false));
                        items.push(Item::Sprite { slot, x, y, zoom, tint: Color::WHITE });
                    } else if let Some(inward) = inward {
                        put(art.tile(style, Key::Tunnel(road_kind(road), inward, false)), Color::WHITE);
                    } else if let Some(tile) = road_tile(&self.city, p) {
                        put(art.tile(style, Key::Road(tile, roll % 4, slope)), Color::WHITE);
                    }
                    let sign = self.city.sign_at(p).map(|side| (side % 2 == 1, self.stats.linked[side]));
                    if let Some((along_x, linked)) = sign {
                        let slot = art.tile(style, Key::Sign(along_x, linked, false));
                        items.push(Item::Sprite { slot, x, y, zoom, tint: Color::WHITE });
                    }
                    let is_wet = flooded.contains(&(p.x, p.y));
                    for sight in traffic.get(&(p.x, p.y)).into_iter().flatten().filter(|_| !is_wet) {
                        let (x, y) = self.camera.point_to_screen(sight.at, sight.up, screen);
                        let slot = art.tile(style, Key::Vehicle(sight.kind, sight.facing));
                        let tint = Color::new(255, 255, 255, sight.alpha);
                        items.push(Item::Sprite { slot, x, y, zoom, tint });
                    }
                    if let Some(tile) = bridge {
                        let slot = art.tile(style, Key::Bridge(tile, true));
                        items.push(Item::Sprite { slot, x, y, zoom, tint: Color::WHITE });
                    }
                    if let Some((along_x, linked)) = sign {
                        let slot = art.tile(style, Key::Sign(along_x, linked, true));
                        items.push(Item::Sprite { slot, x, y, zoom, tint: Color::WHITE });
                    }
                    if let Some(inward) = inward {
                        let slot = art.tile(style, Key::Tunnel(road_kind(road), inward, true));
                        items.push(Item::Sprite { slot, x, y, zoom, tint: Color::WHITE });
                    }
                }
                (Cover::Building(id), _) => {
                    let b = self.city.building(id).expect("tiles point at standing buildings");
                    let slices = self.slices(art, &b.recipe, b.size, b.seed, b.facing);
                    let here = (p.x - b.origin.x, p.y - b.origin.y);
                    let slice = *slices.iter().find(|s| (s.x, s.y) == here).expect("covers its lot");
                    if transparent {
                        put(art.tile(style, grass.clone()), Color::WHITE);
                        put(slice.slot, see_through);
                    } else {
                        // Dark while it is closed.
                        let closed = self.city.repair(b).is_some();
                        put(slice.slot, if closed { Color::new(130, 130, 140, 255) } else { Color::WHITE });
                    }
                    if self.city.is_burning(b) {
                        // On the roof, and not in step with the next one.
                        let frame = (self.clock * 8.0) as u32 + roll;
                        let slot = art.tile(style, Key::Flame(frame % FLAME_FRAMES));
                        let y = y + ((slice.slot.top + 12).min(12) as f32 * zoom) as i32;
                        items.push(Item::Sprite { slot, x, y, zoom, tint: Color::WHITE });
                    }
                }
            }
            let mut put = |slot, tint| items.push(Item::Sprite { slot, x, y, zoom, tint });
            if flooded.contains(&(p.x, p.y)) {
                // Houses stand in it, and must not look as if they were below.
                let depth = if matches!(tile.cover, Cover::Building(_)) { 110 } else { 215 };
                put(
                    art.tile(style, Key::Water(false, false, frame, false)),
                    Color::new(255, 255, 255, depth),
                );
            }
            if let (Some(zone), Cover::Empty | Cover::Trees) = (tile.zone, tile.cover)
                && !flooded.contains(&(p.x, p.y))
            {
                put(art.tile(style, Key::Marker(slope)), faded(zone_color(style, zone), 210));
            }
            if let Some(ruin) = self.city.ruin(p).filter(|_| !flooded.contains(&(p.x, p.y))) {
                let on_water = tile.ground == Ground::Water;
                let key = Key::Rubble(ruin.road.map(road_kind), on_water, roll % 8, slope);
                put(art.tile(style, key), Color::WHITE);
            }
            if let Some(view) = self.view
                && let Some(value) = view.at(&self.city, p)
            {
                let (tint, cover) = view.shade(style, value);
                let lie = if tile.ground == Ground::Water { Slope::FLAT } else { slope };
                // On the road of a bridge, not on the water below it.
                let deck = bridge_at(&self.city, p).filter(|_| view == View::Traffic);
                let y = y - (deck.map_or(0.0, |b| b.height(0.5)) * zoom) as i32;
                let slot = art.tile(style, Key::Shade(lie));
                items.push(Item::Sprite { slot, x, y, zoom, tint: faded(tint, cover) });
            }
            if let Some(at) = storm {
                self.draw_storm_shadow(p, slope, at, (x, y), items);
                // After the tile under its front, or the ground there would cover its foot.
                let tile_of = |x: f32, y: f32| Pos::new((x / 32.0).floor() as i32, (y / 32.0).floor() as i32);
                let front = tile_of(at.0 + STORM_FOOT, at.1 + STORM_FOOT);
                if self.city.tile(tile_of(at.0, at.1)).is_some()
                    && p == Pos::new(front.x.min(last_x), front.y.min(last_y))
                {
                    let (x, y) = self.camera.point_to_screen(at, self.ground_height(at.0, at.1), screen);
                    let slot = art.tile(style, Key::Tornado((self.clock * 12.0) as u32 % STORM_FRAMES));
                    items.push(Item::Sprite { slot, x, y, zoom, tint: Color::WHITE });
                }
            }
            let open_water = tile.ground == Ground::Water;
            for (side, at_edge) in [(Edge::East, p.x == last_x), (Edge::South, p.y == last_y)] {
                if at_edge {
                    let [_, right, near, left] = self.city.corners(p).expect("inside the map");
                    let heights = (near, if side == Edge::East { right } else { left });
                    let slot = art.tile(style, Key::Edge(side, open_water, heights));
                    // Drawn from the lowest land up.
                    let y = y + (low as f32 * STEP * zoom) as i32;
                    items.push(Item::Sprite { slot, x, y, zoom, tint: Color::WHITE });
                }
            }
        }
    }

    /// The part of the shadow of a tornado that falls on one tile. `at` is the tornado in units, `x` and `y` the
    /// tile on screen.
    fn draw_storm_shadow(
        &self,
        p: Pos,
        slope: Slope,
        at: (f32, f32),
        (x, y): (i32, i32),
        items: &mut Vec<Item>,
    ) {
        let (left, top) = (p.x as f32 * 32.0 - at.0, p.y as f32 * 32.0 - at.1);
        if left.abs() > 96.0 || top.abs() > 96.0 {
            return;
        }
        let zoom = self.camera.zoom();
        let tint = Color::new(0, 0, 0, 90);
        // On the road of a bridge, not on the water below it.
        let y = y - (bridge_at(&self.city, p).map_or(0.0, |b| b.height(0.5)) * zoom) as i32;
        let on_screen = |units: i32| (units as f32 * zoom) as i32;
        let is_dark = |px: i32, py: i32| {
            slope.seen_at(px, py).is_some_and(|[u, v, _]| in_storm_shadow(left + u, top + v))
        };
        // Two units at a time, which is one pixel when zoomed out.
        for py in (-2 * STEP as i32..32).step_by(2) {
            let mut dark = (-32..32).step_by(2).filter(|px| is_dark(*px, py));
            let Some(first) = dark.next() else { continue };
            let last = dark.next_back().unwrap_or(first);
            let (width, height) = (on_screen(last + 2 - first), on_screen(2));
            items.push(Item::Fill {
                x: x + on_screen(first),
                y: y + on_screen(py),
                width,
                height,
                color: tint,
            });
        }
    }

    /// What the colours over the map mean.
    fn draw_scale(&self, rl: &RaylibHandle, screen: (i32, i32), items: &mut Vec<Item>) {
        let Some(view) = self.view else { return };
        let (style, (low, high)) = (self.style(), view.scale());
        let interface = &style.interface;
        const STEPS: i32 = 12;
        let name = rl.measure_text(view.name(), TEXT) + 18;
        let (first, last) = (rl.measure_text(low, TEXT) + 10, rl.measure_text(high, TEXT));
        let width = name + first + STEPS * 10 + 10 + last + 24;
        let (x, y) = ((screen.0 - width) / 2, self.top(screen) + 8);
        let plate = faded(interface.background, 235);
        items.push(Item::Fill { x, y, width, height: 32, color: plate });
        let mut text = |text: &str, x, tint| {
            items.push(Item::Text { text: text.into(), x, y: y + 6, color: color(tint) });
        };
        text(view.name(), x + 12, interface.accent);
        text(low, x + 12 + name, interface.foreground);
        text(high, x + width - 12 - last, interface.foreground);
        for n in 0..STEPS {
            let (tint, _) = view.shade(style, n as f32 / (STEPS - 1) as f32);
            let x = x + 12 + name + first + n * 10;
            items.push(Item::Fill { x, y: y + 10, width: 10, height: 12, color: color(tint) });
        }
    }

    /// The walls below a road or building that lies higher than the land.
    fn foundation(&self, p: Pos, low: u8, slope: Slope) -> Option<Key> {
        let (land, surface) = (self.city.corners(p)?, slope.0);
        let visible = [2, 1, 3];
        let drops = visible.map(|i: usize| (surface[i] + low).saturating_sub(land[i]));
        (drops != [0; 3]).then(|| Key::Foundation(visible.map(|i| surface[i]), drops))
    }

    fn draw_boats(
        &self,
        art: &mut Art,
        boats: Option<&Vec<boats::Sight>>,
        screen: (i32, i32),
        items: &mut Vec<Item>,
    ) {
        for sight in boats.into_iter().flatten() {
            let (x, y) = self.camera.point_to_screen(sight.at, sight.up, screen);
            let slot = art.tile(self.style(), Key::Boat(sight.kind, sight.facing));
            let tint = Color::new(255, 255, 255, sight.alpha);
            items.push(Item::Sprite { slot, x, y, zoom: self.camera.zoom(), tint });
        }
    }

    /// Names of the neighbours, where their road begins or where it could.
    fn draw_neighbours(&self, rl: &RaylibHandle, screen: (i32, i32), items: &mut Vec<Item>) {
        let interface = &self.style().interface;
        let (width, height) = (self.city.width(), self.city.height());
        for (side, (_, dx, dy)) in NEIGHBOURS.iter().enumerate() {
            let Some(neighbour) = self.city.neighbour(side) else { continue };
            let linked = self.stats.linked[side];
            let middle = Pos::new((width - 1) * (1 + dx) / 2, (height - 1) * (1 + dy) / 2);
            let at = self.city.sign(side).unwrap_or(middle);
            let (x, y) = self.camera.to_screen(Pos::new(at.x + 2 * dx, at.y + 2 * dy), screen);
            let text = match (linked, self.stats.exits[side]) {
                (true, _) => neighbour.name.clone(),
                (false, true) => format!("{}, no road there yet", neighbour.name),
                (false, false) => format!("{}, bring a road here", neighbour.name),
            };
            let tint = if linked { interface.accent } else { interface.muted };
            label(rl, items, text, (x, y), color(tint), faded(interface.background, 200));
        }
    }

    fn draw_region(&self, art: &mut Art, screen: (i32, i32), items: &mut Vec<Item>) {
        let (style, layout) = (self.style(), self.layout(screen));
        let interface = &style.interface;
        let city_at = |plot| self.city_at(plot);
        // Along the rows from back to front, so towers cover what is behind them.
        let plots: Vec<Plot> = (0..REGION).flat_map(|y| (0..REGION).map(move |x| (x, y))).collect();
        for &plot in &plots {
            let city = city_at(plot);
            let paint = || model(style, city);
            let slot = art.atlas.model(art.rl, art.thread, plot, self.stale, paint);
            let alpha = match (city.is_some(), self.pointed == Some(plot)) {
                (true, _) => 255,
                (false, true) => 90,
                (false, false) => 24,
            };
            let (x, y) = layout.at(plot, 0.0, 0.0);
            let tint = Color::new(255, 255, 255, alpha);
            items.push(Item::Sprite { slot, x, y, zoom: layout.zoom, tint });
        }
        for &(x, y) in &plots {
            for side in [1, 2] {
                let (_, dx, dy) = NEIGHBOURS[side];
                let (Some(a), Some(b)) = (city_at((x, y)), city_at((x + dx, y + dy))) else { continue };
                let (Some(from), Some(to)) = (a.exit(side), b.exit(opposite(side))) else { continue };
                let Some([start, end]) = layout.highway((a, from), (b, to)) else { continue };
                let steps = (end.0 - start.0).abs().max((end.1 - start.1).abs()).max(1);
                for i in (0..=steps).step_by(2) {
                    let (x, y) = (
                        start.0 + (end.0 - start.0) * i / steps - 1,
                        start.1 + (end.1 - start.1) * i / steps - 1,
                    );
                    items.push(Item::Fill { x, y, width: 4, height: 3, color: color(interface.accent) });
                }
            }
        }
        for plot in plots {
            let here = self.is_here(plot);
            let (x, y) = layout.label(plot);
            let Some(city) = city_at(plot) else {
                if self.pointed == Some(plot) {
                    let text = "Start a city".into();
                    label(art.rl, items, text, (x, y), color(interface.accent), Color::BLANK);
                }
                continue;
            };
            let chosen = here || self.pointed == Some(plot);
            let tint = if chosen { interface.accent } else { interface.foreground };
            let name = match &self.renaming {
                Some(name) if here => format!("{name}_"),
                _ => city.name().into(),
            };
            label(art.rl, items, name, (x, y), color(tint), faded(interface.background, 200));
        }
    }

    fn water(&self, p: Pos, frame: u32) -> Key {
        let land = |x, y| self.city.tile(Pos::new(x, y)).is_some_and(|t| t.ground == Ground::Grass);
        Key::Water(land(p.x, p.y - 1), land(p.x - 1, p.y), frame, self.city.is_road(p))
    }

    /// Sprites of a building, or of a plain box when its recipe is gone or no longer fits its lot.
    /// A building's slices. One whose lot does not fit its recipe, turned as it is, is drawn as a box.
    fn slices(
        &self,
        art: &mut Art,
        key: &str,
        size: (i32, i32),
        seed: u32,
        facing: Option<Facing>,
    ) -> Vec<Slice> {
        let style = self.style();
        let drawn = |r: &&Recipe| {
            let (front, lot) = (Facing::ALL[r.front() as usize], (r.size[0], r.size[1]));
            facing.map_or(lot, |facing| facing.lot(front, lot)) == size
        };
        match self.library.recipes.get(key).filter(drawn) {
            Some(recipe) => art.building(style, key, recipe, seed, facing.map(art_facing)),
            None => {
                let (w, d) = (size.0 * 32 - 8, size.1 * 32 - 8);
                let text = format!(
                    "name = \"Missing\"\nzone = \"civic\"\nsize = [{}, {}]\nground = \"earth\"\n\
                     [[part]]\nshape = \"box\"\nat = [4, 4]\nsize = [{w}, {d}]\nheight = 8\n\
                     material = \"wood\"",
                    size.0, size.1
                );
                let recipe = Recipe::parse(&text).expect("a valid placeholder");
                art.building(style, &format!("missing {}x{}", size.0, size.1), &recipe, 0, None)
            }
        }
    }

    fn draw_tool(&self, art: &mut Art, screen: (i32, i32), items: &mut Vec<Item>) {
        let Some(hover) = self.hover else { return };
        let (style, zoom) = (self.style(), self.camera.zoom());
        let (good, bad) = (color(style.interface.accent), color(style.interface.warning));
        let mut mark = |p: Pos, tint: Color| {
            let (x, y) = self.place(p, screen);
            let slot = art.tile(style, Key::Marker(self.lie_of(p).1));
            items.push(Item::Sprite { slot, x, y, zoom, tint });
        };
        match self.tool {
            Tool::None => {
                // One entrance may be hidden behind the hill, so both are marked.
                let both = self.city.tunnel_at(hover).map(|t| [t.from, t.to]);
                match both {
                    Some(both) => both.into_iter().for_each(|p| mark(p, Color::WHITE)),
                    None => mark(hover, Color::WHITE),
                }
            }
            Tool::Tunnel => {
                let works = self.city.check(&Command::Tunnel(hover)).is_ok();
                match self.city.way_through(hover) {
                    Ok(way) => {
                        for p in way.tiles() {
                            let entrance = p == way.from || p == way.to;
                            let tint = if works { good } else { bad };
                            mark(p, if entrance { tint } else { Color::new(255, 255, 255, 110) });
                        }
                    }
                    Err(_) => mark(hover, bad),
                }
            }
            Tool::Land(up) => {
                let Some((origin, size)) = self.dragged_area() else { return };
                let works = self.city.check(&Command::Shape(origin, size, up)).is_ok();
                for p in footprint(origin, size) {
                    mark(p, if works { good } else { bad });
                }
                // Every corner that would move.
                for (p, _) in self.city.shaping(origin, size, up).unwrap_or_default() {
                    let height = self.city.corner(p).unwrap_or(0) as f32 * STEP;
                    let at = (p.x as f32 * 32.0, p.y as f32 * 32.0);
                    let (x, y) = self.camera.point_to_screen(at, height, screen);
                    let dark = color(style.interface.background);
                    items.push(Item::Fill { x: x - 4, y: y - 4, width: 8, height: 8, color: dark });
                    items.push(Item::Fill { x: x - 2, y: y - 2, width: 4, height: 4, color: good });
                }
            }
            Tool::Trees => {
                let works = self.city.check(&Command::Trees(hover)).is_ok();
                mark(hover, if works { good } else { bad });
            }
            Tool::Road(_) | Tool::Bulldoze | Tool::Zone(_) => {
                let tiles = if self.drag.is_some() { self.dragged_tiles() } else { vec![hover] };
                let tint = match self.tool {
                    Tool::Zone(zone) => color(zone_color(style, zone)),
                    Tool::Road(_) => good,
                    _ => bad,
                };
                for p in tiles {
                    let already = matches!(self.tool, Tool::Road(_)) && self.city.is_road(p);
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
                let Command::Build(building) = command else { return };
                if let Use::Service(service) = building.purpose {
                    self.draw_reach(art, &building, service, screen, items);
                }
                let mut mark = |p: Pos, tint: Color| {
                    let (x, y) = self.place(p, screen);
                    let slot = art.tile(style, Key::Marker(self.lie_of(p).1));
                    items.push(Item::Sprite { slot, x, y, zoom, tint });
                };
                let Building { recipe, origin, size, seed, facing, .. } = building;
                for p in footprint(origin, size) {
                    mark(p, if works { good } else { bad });
                }
                let tint =
                    if works { Color::new(255, 255, 255, 190) } else { Color::new(255, 110, 110, 130) };
                // Where it would stand, on its foundation.
                let up = self.city.lot_level(origin, size).or(self.city.corner(origin)).unwrap_or(0);
                for s in self.slices(art, &recipe, size, seed, facing) {
                    let (x, y) = self.camera.to_screen(Pos::new(origin.x + s.x, origin.y + s.y), screen);
                    let y = y - (up as f32 * STEP * zoom) as i32;
                    items.push(Item::Sprite { slot: s.slot, x, y, zoom, tint });
                }
            }
        }
    }

    /// The area a new station would serve, and what is served already.
    fn draw_reach(
        &self,
        art: &mut Art,
        planned: &Building,
        service: Service,
        screen: (i32, i32),
        items: &mut Vec<Item>,
    ) {
        let (style, zoom) = (self.style(), self.camera.zoom());
        let existing: Vec<&Building> =
            self.city.buildings().filter(|b| b.purpose == Use::Service(service)).collect();
        for p in footprint(Pos::new(0, 0), (self.city.width(), self.city.height())) {
            let tint = if planned.serves(p, service) {
                faded(style.interface.accent, 150)
            } else if existing.iter().any(|b| b.serves(p, service)) {
                faded(style.interface.foreground, 90)
            } else {
                continue;
            };
            let (x, y) = self.place(p, screen);
            let slot = art.tile(style, Key::Marker(self.lie_of(p).1));
            items.push(Item::Sprite { slot, x, y, zoom, tint });
        }
    }

    /// Every recipe in many variations, one recipe per row.
    fn draw_preview(&mut self, art: &mut Art, screen: (i32, i32), items: &mut Vec<Item>) {
        let zoom = self.camera.zoom().clamp(1.0, 2.0);
        let scaled = |v: i32| (v as f32 * zoom) as i32;
        let interface = self.style().interface.clone();
        let mut y = self.top(screen) + 16 - self.scroll;

        for problem in &self.library.problems {
            for text in wrap(problem, (screen.0 - 48) as usize / 12) {
                items.push(Item::Text { text, x: 24, y, color: color(interface.warning) });
                y += TEXT + 4;
            }
            y += 12;
        }
        for key in &self.menu {
            let recipe = &self.library.recipes[key];
            // Turned like the building in hand, so recipes can be seen from every side.
            let size =
                self.facing.lot(Facing::ALL[recipe.front() as usize], (recipe.size[0], recipe.size[1]));
            let step = scaled((size.0 + size.1) * 32 + 12);
            let count = ((screen.0 - 24) / step).clamp(1, VARIATIONS as i32) as u32;
            let facing = Some(self.facing);
            let row: Vec<Vec<Slice>> =
                (0..count).map(|n| self.slices(art, key, size, self.seed + n, facing)).collect();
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
            let (x, y) = self.place(change.at, screen);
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

    /// The bar along the bottom, and a line of advice above it.
    fn draw_status(&self, rl: &RaylibHandle, screen: (i32, i32), items: &mut Vec<Item>) {
        let style = self.style();
        let interface = &style.interface;
        let top = screen.1 - STATUS;
        let (width, height) = (screen.0, STATUS);
        items.push(Item::Fill { x: 0, y: top, width, height, color: color(interface.background) });
        items.push(Item::Fill { x: 0, y: top, width, height: 1, color: faded(interface.muted, 160) });
        let y = top + (STATUS - TEXT) / 2 + 1;

        // From the right edge inwards, most important first. What does not fit is left out.
        let mut right = screen.0 - 12;
        let mut left = 12;
        if !self.preview && !self.in_region {
            for (zone, demand) in [Use::Industrial, Use::Commercial, Use::Residential]
                .into_iter()
                .zip(self.stats.demand.iter().rev())
            {
                right -= 8;
                let length = ((demand.abs() * 12.0).round() as i32).max(1);
                let y = top + STATUS / 2 - if *demand > 0.0 { length } else { 0 };
                let tint = color(zone_color(style, zone));
                items.push(Item::Fill { x: right, y, width: 6, height: length, color: tint });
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
        } else if self.in_region {
            let lived_in = self.regions.numbers().contains(&self.shown)
                || (self.city.plot().is_some() && self.city.region() == self.shown);
            let region = if lived_in { format!("region {}", self.shown) } else { "a new region".into() };
            let mut facts =
                vec![(region, interface.foreground), (", . other regions".into(), interface.muted)];
            if self.title.is_none() {
                facts.push(("r rename this city".into(), interface.muted));
            }
            facts.push(("m back".into(), interface.muted));
            facts
        } else {
            let funds = self.city.funds();
            let balance = self.stats.balance();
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

        let notice = self.notice.as_ref().map(|(text, _)| (text.clone(), false));
        let advice = || match self.advice() {
            Some(text) => Some((text.into(), false)),
            None => need(&self.city, &self.stats),
        };
        let message = notice.or_else(|| advice().filter(|_| !self.in_region));
        if let Some((text, urgent)) = message.filter(|_| !self.preview) {
            let lines = wrap(&text, (screen.0 - 24).max(120) as usize / 12);
            let first = top - lines.len() as i32 * 28;
            let ink = if urgent { interface.warning } else { interface.foreground };
            for (i, text) in lines.into_iter().enumerate() {
                let (width, top) = (rl.measure_text(&text, TEXT) + 24, first + i as i32 * 28);
                items.push(Item::Fill {
                    x: 0,
                    y: top,
                    width,
                    height: 28,
                    color: faded(interface.background, 235),
                });
                items.push(Item::Text { text, x: 12, y: top + 4, color: color(ink) });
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
            roads |= matches!(tile.cover, Cover::Road(_));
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
        if self.in_region {
            let shown = match self.pointed {
                Some(plot) if !self.is_here(plot) => match self.regions.at(self.shown, plot) {
                    Some(city) => city,
                    None => return ("Free land".into(), format!("start with {}", money(STARTING_FUNDS))),
                },
                // The town behind the title screen is not one of them.
                _ if self.title.is_some() => {
                    return ("Your cities".into(), "click one to play it, or free land for a new one".into());
                }
                _ => &self.city,
            };
            let people = thousands(shown.stats().residents);
            return (shown.name().into(), format!("{people} people  {}", money(shown.funds())));
        }
        let dragged = || {
            let costs = self.dragged_tiles().into_iter().map(|p| self.stroke(p));
            let cost: i64 = costs.filter(|c| self.city.check(c).is_ok()).map(|c| self.city.cost(&c)).sum();
            if self.drag.is_some() { money(cost) } else { String::new() }
        };
        match self.tool {
            Tool::None => {
                let seen = |p| self.view.and_then(|view| view.describe(&self.city, p));
                let detail = self.hover.map(|p| seen(p).unwrap_or_else(|| self.describe_tile(p)));
                (self.city.name().into(), detail.unwrap_or_default())
            }
            Tool::Road(road) => {
                let detail = match self.drag {
                    Some(_) => dragged(),
                    None => format!("{} a tile, {} trips a day", money(road.price()), road.capacity()),
                };
                (road_name(road).into(), detail)
            }
            Tool::Land(up) => {
                let area = self.dragged_area();
                let detail = area.map(|(origin, size)| {
                    let command = Command::Shape(origin, size, up);
                    match self.city.check(&command) {
                        Err(Refused::TooExpensive) | Ok(()) => money(self.city.cost(&command)),
                        Err(refused) => reason(refused).unwrap_or_default().into(),
                    }
                });
                (if up { "Raise land" } else { "Lower land" }.into(), detail.unwrap_or_default())
            }
            Tool::Tunnel => {
                let detail = self.hover.map(|p| match self.city.check(&Command::Tunnel(p)) {
                    Err(refused) if refused != Refused::TooExpensive => {
                        reason(refused).unwrap_or("Something is in the way").into()
                    }
                    _ => {
                        let length = self.city.way_through(p).map_or(0, |way| way.length());
                        format!("{length} tiles, {}", money(self.city.cost(&Command::Tunnel(p))))
                    }
                });
                ("Tunnel".into(), detail.unwrap_or_default())
            }
            Tool::Trees => ("Trees".into(), String::new()),
            Tool::Bulldoze => ("Bulldoze".into(), dragged()),
            Tool::Zone(Use::Residential) => ("Homes".into(), dragged()),
            Tool::Zone(Use::Commercial) => ("Shops".into(), dragged()),
            Tool::Zone(_) => ("Industry".into(), dragged()),
            Tool::Build => {
                let detail = self.chosen_building(Pos::new(0, 0)).map(|b| {
                    let name = self.library.recipes[&b.recipe].name.clone();
                    let upkeep = match b.upkeep() {
                        0 => String::new(),
                        upkeep => format!(", {} a month", money(upkeep)),
                    };
                    let visitors = match b.seats() {
                        0 => String::new(),
                        seats => format!(", {seats} visitors"),
                    };
                    format!("{name} {}{upkeep}{visitors}", money(self.city.cost(&Command::Build(b))))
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
            if self.city.repair(b).is_some() {
                return format!("{name}, closed for repairs");
            }
            let missing = self.city.missing(p, b.purpose, self.stats.residents);
            if let Some(service) = missing.first() {
                return format!("{name}, needs {}", service_name(*service));
            }
            return match b.purpose {
                Use::Residential => format!("{name}, {} people", b.people()),
                Use::Culture | Use::Landmark(_) => format!("{name}, room for {} visitors", b.seats()),
                Use::Civic | Use::Service(_) | Use::Government => name.into(),
                _ => format!("{name}, {} jobs", b.people()),
            };
        }
        if let Some(tunnel) = self.city.tunnel_at(p) {
            return format!("Tunnel, {} tiles", tunnel.length());
        }
        if let Cover::Road(road) = tile.cover {
            return format!("{}, {:.0}% full", road_name(road), self.city.traffic(p) * 100.0);
        }
        if let Some(road) = self.city.ruin(p).and_then(|r| r.road) {
            return format!("Broken {}, half price to rebuild", road_name(road).to_lowercase());
        }
        match tile.zone {
            Some(_) if !self.city.has_road(p, (1, 1)) => "Too far from a road".into(),
            Some(Use::Residential) => "Zoned for homes".into(),
            Some(Use::Commercial) => "Zoned for shops".into(),
            Some(_) => "Zoned for industry".into(),
            None if !self.city.is_level(p) => "Slope".into(),
            None => String::new(),
        }
    }

    fn draw_help(&self, screen: (i32, i32), items: &mut Vec<Item>) {
        let interface = &self.style().interface;
        const COLUMN: i32 = 500;
        // Two columns where they fit. A narrow window gets one, with less space between the lines.
        let columns = if screen.0 >= 2 * COLUMN + 60 { 2 } else { 1 };
        let rows = (KEYS.len() as i32 + columns - 1) / columns;
        let line = ((screen.1 - 40) / rows).clamp(TEXT, TEXT + 8);
        let (width, height) = (columns * COLUMN + 40, rows * line + 36);
        let (x, y) = ((screen.0 - width) / 2, ((screen.1 - height) / 2).max(2));
        let border = color(interface.accent);
        items.push(Item::Fill { x: x - 2, y: y - 2, width: width + 4, height: height + 4, color: border });
        items.push(Item::Fill { x, y, width, height, color: color(interface.background) });
        for (i, (key, what)) in KEYS.iter().enumerate() {
            let i = i as i32;
            let (x, y) = (x + i / rows * COLUMN, y + 20 + i % rows * line);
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

/// Every order costs money, so a city with all of it has nothing worth keeping.
fn is_untouched(city: &City) -> bool {
    city.funds() == STARTING_FUNDS && city.building_count() == 0
}

/// Text with a plate behind it, around a point.
fn label(
    rl: &RaylibHandle,
    items: &mut Vec<Item>,
    text: String,
    (x, y): (i32, i32),
    ink: Color,
    plate: Color,
) {
    let width = rl.measure_text(&text, TEXT);
    let (x, y) = (x - width / 2, y - TEXT / 2);
    items.push(Item::Fill { x: x - 8, y: y - 4, width: width + 16, height: TEXT + 6, color: plate });
    items.push(Item::Text { text, x, y, color: ink });
}

pub fn zone_color(style: &Style, zone: Use) -> Rgb {
    let interface = &style.interface;
    match zone {
        Use::Residential => interface.residential,
        Use::Commercial => interface.commercial,
        Use::Industrial => interface.industrial,
        _ => interface.foreground,
    }
}

pub fn service_name(service: Service) -> &'static str {
    match service {
        Service::Fire => "a fire station",
        Service::Police => "police",
        Service::School => "a school",
        Service::Hospital => "a hospital",
    }
}

/// 1234567 as 1,234,567.
pub fn road_name(road: Road) -> &'static str {
    ["Street", "Avenue", "Highway"][road as usize]
}

pub fn disaster_name(kind: DisasterKind) -> &'static str {
    ["Drought", "Flood", "Tornado"][kind as usize]
}

pub fn landmark_name(landmark: Landmark) -> &'static str {
    ["Lighthouse", "Observatory", "Palm house", "Opera house", "Trade hall", "TV tower", "Memorial"]
        [landmark as usize]
}

/// What a city still has to do for a landmark, in a few words.
pub fn wish_text(wish: Wish) -> String {
    match wish {
        Wish::People(n) => format!("Needs {} people", thousands(n)),
        Wish::Schools(share) => format!("Schools for {:.0}%", share * 100.0),
        Wish::CleanAir(most) => format!("Pollution below {:.0}%", most * 100.0),
        Wish::Visitors(n) => format!("Needs {n} visitors"),
        Wish::Neighbours(n) => format!("Connect {n} cities"),
        Wish::Recovery => "Recover from a disaster".into(),
    }
}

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
/// Why something is not possible, where the player could not guess it.
fn reason(refused: Refused) -> Option<&'static str> {
    match refused {
        Refused::TooExpensive => Some("Not enough money"),
        Refused::OverLimit => Some("The bank lends no more than this city can carry"),
        Refused::NothingOwed => Some("Nothing is owed to the bank"),
        Refused::Border => Some("This road leads to the next city, and stays"),
        Refused::Sloped => Some("Too steep to build on. Level it with h or l"),
        Refused::Shore => Some("The shore cannot be moved"),
        Refused::Held => Some("A road, building or tunnel is in the way"),
        Refused::Limit => Some("This is as far as it goes"),
        Refused::NoSlope => Some("Point at a slope that climbs straight ahead"),
        Refused::NoWayOut => Some("No matching slope on the other side"),
        Refused::TooLong => Some("Too long for a tunnel"),
        Refused::NotEarned => Some("Not earned yet. Press k to see what is missing"),
        Refused::OnlyOne => Some("There can only be one of these"),
        Refused::NotByWater => Some("A lighthouse has to stand beside water"),
        Refused::TooLow => Some("An observatory needs a hill. Raise one with h"),
        _ => None,
    }
}

struct Art<'a> {
    rl: &'a mut RaylibHandle,
    thread: &'a RaylibThread,
    atlas: &'a mut Atlas,
}

impl Art<'_> {
    fn tile(&mut self, style: &Style, key: Key) -> crate::atlas::Slot {
        self.atlas.tile(self.rl, self.thread, style, key)
    }

    fn building(
        &mut self,
        style: &Style,
        key: &str,
        recipe: &Recipe,
        seed: u32,
        facing: Option<art::Facing>,
    ) -> Vec<Slice> {
        self.atlas.building(self.rl, self.thread, style, recipe, (key.into(), seed, facing)).to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::title::{self, Choice};

    fn empty(side: i32) -> Game {
        Game::with_city(City::flat(side, side), Library::load(), false)
    }

    fn drag(game: &mut Game, tool: Tool, from: Pos, to: Pos) {
        game.take(tool);
        (game.drag, game.hover) = (Some(from), Some(to));
        game.finish_drag();
    }

    #[test]
    fn every_tile_of_a_hill_can_be_pointed_at() {
        let mut game = Game::with_city(City::generate(96, 96, 4), Library::load(), false);
        let screen = (1280, 720);
        for zoom in [0.5, 1.0, 3.0] {
            game.camera.set_zoom(zoom);
            for p in footprint(Pos::new(0, 0), (96, 96)) {
                for (x, y) in [(16.0, 16.0), (4.0, 27.0), (27.0, 4.0), (4.0, 4.0), (27.0, 27.0)] {
                    let at = (p.x as f32 * 32.0 + x, p.y as f32 * 32.0 + y);
                    let up = game.ground_height(at.0, at.1);
                    let (x, y) = game.camera.point_to_screen(at, up, screen);
                    assert_eq!(game.tile_under((x as f32, y as f32), screen), p, "zoom {zoom}");
                }
            }
        }
    }

    #[test]
    fn dragging_raises_an_area_and_refusals_are_explained() {
        let mut game = empty(20);
        drag(&mut game, Tool::Land(true), Pos::new(9, 9), Pos::new(6, 7));
        assert_eq!(game.city.corners(Pos::new(6, 7)), Some([1; 4]));
        assert_eq!(game.city.corners(Pos::new(9, 9)), Some([1; 4]));
        assert!(game.city.is_level(Pos::new(3, 3)) && game.drag.is_none());
        drag(&mut game, Tool::Road(Road::Street), Pos::new(3, 8), Pos::new(12, 8));
        assert!((3..=12).all(|x| game.city.is_road(Pos::new(x, 8))), "over the hill");
        drag(&mut game, Tool::Land(true), Pos::new(7, 8), Pos::new(7, 8));
        assert!(game.notice.as_ref().unwrap().0.contains("road"));
        drag(&mut game, Tool::Land(false), Pos::new(15, 15), Pos::new(16, 16));
        assert!(game.notice.as_ref().unwrap().0.contains("far"));
    }

    #[test]
    fn dragging_builds_an_l_of_road_and_bulldozes_a_rectangle() {
        let mut game = empty(12);
        // Backwards on purpose: up and to the left.
        drag(&mut game, Tool::Road(Road::Street), Pos::new(9, 6), Pos::new(2, 3));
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
        game.take(Tool::Road(Road::Street));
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
            game.city.grant_landmarks();
            game.city.set_funds(1_000_000);
            (game.chosen, game.hover) = (i, Some(Pos::new(1, 1)));
            let command = game.building_to_place().unwrap();
            // Two landmarks are particular about their place, even here.
            let expected = match &command {
                Command::Build(b) if b.purpose == Use::Landmark(Landmark::Lighthouse) => {
                    Err(Refused::NotByWater)
                }
                Command::Build(b) if b.purpose == Use::Landmark(Landmark::Observatory) => {
                    Err(Refused::TooLow)
                }
                _ => Ok(()),
            };
            assert_eq!(game.city.apply(command), expected);
        }
    }

    #[test]
    fn the_road_key_goes_through_every_size_and_dragging_widens() {
        let mut game = empty(12);
        for road in [Road::Street, Road::Avenue, Road::Highway, Road::Street] {
            game.take(Tool::Road(game.next_road()));
            assert!(game.tool == Tool::Road(road));
        }
        let (from, to) = (Pos::new(1, 5), Pos::new(9, 5));
        drag(&mut game, Tool::Road(Road::Street), from, to);
        drag(&mut game, Tool::Road(Road::Avenue), from, Pos::new(5, 5));
        // A street across an avenue leaves it as it is.
        drag(&mut game, Tool::Road(Road::Street), Pos::new(3, 2), Pos::new(3, 8));
        assert_eq!(game.city.road(Pos::new(3, 5)), Some(Road::Avenue));
        assert_eq!(game.city.road(Pos::new(3, 4)), Some(Road::Street));
        assert_eq!(game.city.road(to), Some(Road::Street));
    }

    #[test]
    fn disasters_are_announced_slow_the_game_down_and_can_be_visited() {
        let mut game = Game::with_city(City::generate(96, 96, 4), Library::load(), false);
        demo::town(&game.library, &mut game.city, Pos::new(48, 48));
        game.city.refresh();
        for kind in DisasterKind::ALL {
            let name = disaster_name(kind);
            game.threaten(kind).unwrap();
            assert!(need(&game.city, &game.stats).unwrap().0.contains(name));
            assert_eq!(game.disaster_place().is_some(), kind != DisasterKind::Drought);
            game.speed = 3;
            let mut told = Vec::new();
            while game.city.disaster().is_some() {
                game.notice = None;
                game.pass_day();
                told.extend(game.notice.take().map(|n| n.0).filter(|n| n.contains(&name.to_lowercase())));
            }
            assert_eq!(game.speed, 1);
            assert!(told.len() == 2 && told[1].contains("over"), "{told:?}");
        }
    }

    #[test]
    fn what_happens_is_heard_once() {
        let mut game = Game::with_city(City::flat(20, 20), Library::load(), false);
        game.listen();
        for x in 2..9 {
            game.order(Command::Road(Road::Street, Pos::new(x, 5))).unwrap();
        }
        assert_eq!(game.listen(), [Sound::Road]);
        assert!(game.listen().is_empty());
        // Holding the button repeats the message, but not the sound.
        game.city.set_funds(0);
        for _ in 0..3 {
            assert!(game.order(Command::Road(Road::Highway, Pos::new(3, 5))).is_err());
        }
        assert_eq!(game.listen(), [Sound::Refused]);
        assert!(game.order(Command::Road(Road::Highway, Pos::new(3, 5))).is_err());
        assert!(game.listen().is_empty());

        let mut game = Game::with_city(City::generate(96, 96, 4), Library::load(), false);
        demo::town(&game.library, &mut game.city, Pos::new(48, 48));
        game.city.refresh();
        game.threaten(DisasterKind::Tornado).unwrap();
        let mut heard = Vec::new();
        while game.city.disaster().is_some() {
            game.pass_day();
            heard.extend(game.listen());
        }
        assert!(heard.contains(&Sound::Disaster));
    }

    #[test]
    fn the_surroundings_follow_the_camera() {
        let screen = (1280, 720);
        let mut game = Game::with_city(City::generate(96, 96, 4), Library::load(), false);
        let [_, birds, ..] = game.surroundings(screen);
        demo::town(&game.library, &mut game.city, Pos::new(48, 48));
        (0..90).for_each(|_| game.pass_day());
        game.city.refresh();
        game.look_at((48, 48));
        let town = game.surroundings(screen);
        assert!(birds > 0.15 && town[0] > 0.2 && town[1] < birds && town[4] == 0.0, "{birds} {town:?}");
        let lake = footprint(Pos::new(0, 0), (96, 96))
            .find(|p| {
                footprint(*p, (6, 6)).all(|p| game.city.tile(p).is_some_and(|t| t.ground == Ground::Water))
            })
            .unwrap();
        game.look_at((lake.x + 3, lake.y + 3));
        assert!(game.surroundings(screen)[2] > 0.3);

        game.threaten(DisasterKind::Tornado).unwrap();
        while !game.city.disaster().unwrap().is_raging() {
            assert_eq!(game.surroundings(screen)[4], 0.0);
            game.pass_day();
        }
        // As long as it lasts, and loudest close by.
        while game.city.disaster().is_some() {
            game.look_at((0, 0));
            let far = game.surroundings(screen)[4];
            game.look_at_disaster();
            let near = game.surroundings(screen)[4];
            assert!(far >= 0.3 && near > 0.9 && near >= far, "{far} {near}");
            game.pass_day();
        }
        assert_eq!(game.surroundings(screen)[4], 0.0);
        game.paused = true;
        assert_eq!(game.surroundings(screen)[0], 0.0);
        game.in_region = true;
        assert_eq!(game.surroundings(screen), Surroundings::default());
    }

    #[test]
    fn number_keys_pick_the_right_public_building() {
        let mut game = empty(12);
        for purpose in PUBLIC {
            game.take_public(purpose);
            let first = game.chosen_building(Pos::new(0, 0)).unwrap();
            assert_eq!(first.purpose, purpose);
            game.take_public(purpose);
            let second = game.chosen_building(Pos::new(0, 0)).unwrap();
            let designs = game.designs.iter().filter(|d| d.purpose == purpose).count();
            assert_eq!(second.purpose, purpose);
            assert_eq!(second.recipe == first.recipe, designs == 1, "pressing again shows the next one");
        }
    }

    #[test]
    fn a_normal_game_only_places_public_buildings() {
        let game = empty(6);
        assert!(!game.placeable.is_empty() && game.placeable.len() < game.menu.len());
        assert!(game.chosen_building(Pos::new(0, 0)).unwrap().purpose.is_public());
    }

    /// Follows the advice on screen, then waits. This is the first ten minutes of a new player.
    #[test]
    fn following_the_advice_leads_to_a_living_city() {
        let mut game = empty(30);
        assert!(game.advice().unwrap().contains("road"));
        for y in [5, 10, 15] {
            drag(&mut game, Tool::Road(Road::Street), Pos::new(2, y), Pos::new(25, y));
        }
        drag(&mut game, Tool::Road(Road::Street), Pos::new(2, 5), Pos::new(2, 15));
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

    /// `,` and `.` turn the building in hand. A long one then lies across, and stays turned when built.
    #[test]
    fn the_building_in_hand_turns() {
        let mut game = empty(12);
        game.city.set_funds(1_000_000);
        let station = "fire_station".to_string();
        let as_drawn = game.building_of(&station, Pos::new(2, 2)).unwrap();
        assert_eq!((as_drawn.size, as_drawn.facing), ((2, 1), Some(Facing::South)));
        game.facing = game.facing.turned(1);
        let turned = game.building_of(&station, Pos::new(2, 2)).unwrap();
        assert_eq!((turned.size, turned.facing), ((1, 2), Some(Facing::West)));
        game.order(Command::Build(turned)).unwrap();
        let built = game.city.buildings().next().unwrap();
        assert_eq!((built.size, built.facing), ((1, 2), Some(Facing::West)));
        assert!(game.city.to_text().contains(" W fire_station"));
    }

    #[test]
    fn traveling_keeps_every_city_and_connects_them() {
        let folder = std::env::temp_dir().join(format!("omarcity-travel-{}", std::process::id()));
        let mut game = empty(12);
        game.regions = Regions::load(folder.clone());
        game.city.settle((1, 1));
        game.save_to = Some(folder.join("city.txt"));
        let settle = |game: &mut Game, from: i32, to: i32| {
            // On any map: a road over land and water, and one house beside it.
            game.city = {
                let mut flat = City::flat(12, 12);
                flat.settle(game.city.plot().unwrap());
                flat.rename(game.city.name());
                flat
            };
            drag(game, Tool::Road(Road::Street), Pos::new(from, 5), Pos::new(to, 5));
            let mut house = game.chosen_building(Pos::new(5, 6)).unwrap();
            (house.purpose, house.size) = (Use::Residential, (2, 2));
            game.order(Command::Build(house)).unwrap();
        };
        settle(&mut game, 5, 11);
        let first = game.city.to_text();

        // Only looking leaves nothing behind.
        game.travel((1, 0));
        assert_eq!(game.save(), Ok(false));
        game.travel((2, 1));
        assert_eq!(game.regions.sites.len(), 1);
        assert!(!game.stats.linked[3], "nothing is built here yet");
        settle(&mut game, 0, 6);
        let second = game.city.to_text();

        // Each city now knows where the sign between them stands: where the first road already left.
        let without_signs = |text: String| {
            text.lines().filter(|l| !l.starts_with("sign ")).map(String::from).collect::<Vec<_>>()
        };
        game.travel((1, 1));
        assert_eq!(without_signs(game.city.to_text()), without_signs(first.clone()));
        assert_eq!(game.city.sign(1), Some(Pos::new(11, 5)));
        assert!(game.stats.linked[1] && game.stats.trade >= 0);
        let first = game.city.to_text();
        game.travel((2, 1));
        assert_eq!(without_signs(game.city.to_text()), without_signs(second));
        assert_eq!(game.city.sign(3), Some(Pos::new(0, 5)));
        assert!(game.stats.linked[3]);
        let second = game.city.to_text();
        game.travel((1, 1));

        let on_disk = Regions::load(folder.clone());
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(on_disk.at(1, (1, 1)).unwrap().to_text(), first);
        assert_eq!(on_disk.at(1, (2, 1)).unwrap().to_text(), second);
        assert_eq!(on_disk.sites.len(), 2);
    }

    /// A title screen over a region kept in `folder`, as the game starts without options.
    fn title_screen(folder: &std::path::Path) -> Game {
        let mut game = empty(4);
        (game.regions, game.keep) = (Regions::load(folder.to_path_buf()), true);
        game.begin(Start::Title, DEMO_SEED).unwrap();
        game
    }

    #[test]
    fn the_title_screen_leads_to_every_kind_of_game_and_back() {
        let folder = std::env::temp_dir().join(format!("omarcity-title-{}", std::process::id()));
        let screen = (1280, 720);
        let mut game = title_screen(&folder);
        assert!(game.title.is_some() && game.windows.is_empty() && game.save_to.is_none());
        assert_eq!(game.top(screen), 0, "no toolbar");
        assert!(game.latest.is_none(), "nothing to continue yet");

        // Clicked, like a player would.
        let choices = title::choices(Page::Menu, game.title_offer());
        let (_, window) = title::layout(screen, choices.len());
        let new = choices.iter().position(|c| *c == Choice::New).unwrap();
        game.click_at(title::row(window, new).middle(), screen);
        assert!(game.title.is_none() && game.city.plot().is_some() && game.save_to.is_some());
        assert!(game.statistics().is_some(), "a real city starts with its statistics");
        drag(&mut game, Tool::Road(Road::Street), Pos::new(40, 40), Pos::new(50, 40));
        let name = game.city.name().to_string();

        game.go_to_title();
        assert!(game.title.is_some() && game.city.plot().is_none(), "the demo town again");
        assert!(game.latest.as_ref().is_some_and(|l| l.starts_with(&name)));
        assert_eq!(Regions::load(folder.clone()).sites.len(), 1, "saved on the way out");

        game.pick(Choice::Continue);
        assert_eq!(game.city.name(), name);
        assert!(game.title.is_none() && game.save_to.is_some());

        game.go_to_title();
        game.pick(Choice::Sandbox);
        assert!(game.sandbox && game.save_to.is_none() && game.city.funds() > 1_000_000);
        game.go_to_title();
        assert!(!game.sandbox && game.regions.sites.len() == 1, "a sandbox is never kept");

        game.pick(Choice::Options);
        assert_eq!(game.title, Some(Page::Options));
        let (muted, style) = (game.muted, game.style.clone());
        game.pick(Choice::Sound);
        game.pick(Choice::Style);
        assert!(game.muted != muted && game.style != style);
        game.pick(Choice::Back);
        assert_eq!(game.title, Some(Page::Menu));

        game.pick(Choice::Cities);
        assert!(game.in_region && game.title.is_some());
        let free = game.regions.free_plot(game.shown).unwrap();
        game.travel(free);
        assert!(game.title.is_none() && game.city.plot() == Some(free));
        game.go_to_title();

        // A new city may join the first one, or start a region of its own.
        game.pick(Choice::New);
        assert_eq!(game.title, Some(Page::New));
        game.pick(Choice::NextDoor);
        let (x, y) = game.city.plot().unwrap();
        assert!(game.city.region() == 1 && (x - 1).abs() + (y - 1).abs() == 1, "beside the middle");
        drag(&mut game, Tool::Road(Road::Street), Pos::new(40, 40), Pos::new(50, 40));
        game.go_to_title();
        game.pick(Choice::New);
        game.pick(Choice::Fresh);
        assert!(game.city.region() == 2 && game.city.plot() == Some((1, 1)));
        assert!((0..4).all(|side| game.city.neighbour(side).is_none()), "nobody beside it");
        drag(&mut game, Tool::Road(Road::Street), Pos::new(40, 40), Pos::new(50, 40));

        // The region screen shows the region of the city, and goes through the others.
        game.open_region();
        assert_eq!(game.shown, 2);
        game.next_region(1);
        assert!(game.shown == 3 && game.city_at((1, 1)).is_none(), "a new region, empty");
        game.next_region(1);
        assert_eq!(game.shown, 1);
        assert!(game.city_at((1, 1)).is_some_and(|c| c.name() == name));
        game.travel((1, 1));
        assert_eq!(game.city.name(), name);
        game.go_to_title();
        assert_eq!(Regions::load(folder.clone()).numbers(), [1, 2]);

        game.pick(Choice::Quit);
        assert!(game.quit);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_town_behind_the_title_screen_is_only_for_show() {
        let folder = std::env::temp_dir().join(format!("omarcity-show-{}", std::process::id()));
        let mut game = title_screen(&folder);
        game.hear(Sound::Fire);
        game.hear(Sound::Click);
        game.tell("Something is on fire".into());
        assert_eq!(game.listen(), vec![Sound::Click]);
        assert!(game.notice.is_none());
        game.skip_days(30);
        assert_eq!(game.save(), Ok(false));
        assert!(!folder.exists(), "nothing written");
    }

    #[test]
    fn running_out_of_money_stops_a_drag_and_says_so() {
        let mut game = empty(12);
        game.city.set_funds(35);
        drag(&mut game, Tool::Road(Road::Street), Pos::new(0, 0), Pos::new(9, 0));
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
