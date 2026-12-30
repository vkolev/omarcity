//! Generates sprites the first time they are needed and keeps them on the graphics card.

use omarcity_art::{
    self as art, Boat, BridgeTile, Edge, Icon, Recipe, RoadKind, RoadTile, Slope, Sprite, Style, TileSprite,
    Vehicle,
};
use raylib::prelude::*;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{available_parallelism, scope};

const PAGE: i32 = 2048;
/// How many variations each recipe and terrain tile has.
pub const VARIATIONS: u32 = 16;

/// Everything that has a sprite.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Grass(u32, Slope),
    Trees(u32, Slope),
    /// Land to the north, land to the west, animation frame, under a bridge.
    Water(bool, bool, u32, bool),
    Road(RoadTile, u32, Slope),
    /// Heights and drops at the near, right and left corner.
    Foundation([u8; 3], [u8; 3]),
    /// The flag selects the part in front of the traffic.
    Bridge(BridgeTile, bool),
    /// The sign towards a neighbour: whether the road runs along x, whether it is linked, and the part in front.
    Sign(bool, bool, bool),
    /// The side that leads into the hill. The flag selects the part in front of the traffic.
    Tunnel(RoadKind, usize, bool),
    Vehicle(Vehicle, u8),
    Boat(Boat, u8),
    /// Water or land, and the heights of the near corner and the one at the side.
    Edge(Edge, bool, (u8, u8)),
    Marker(Slope),
    Shade(Slope),
    Flame(u32),
    Tornado(u32),
    /// The road that was here if any, whether it is in the water, and the variation.
    Rubble(Option<RoadKind>, bool, u32, Slope),
    Icon(Icon),
    /// The name of the game, built of houses.
    Logo,
}

/// A sprite on the graphics card.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub page: usize,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// Offset from the top corner of the tile.
    pub left: i32,
    pub top: i32,
}

/// One tile's share of a building.
#[derive(Clone, Copy, Debug)]
pub struct Slice {
    pub x: i32,
    pub y: i32,
    pub slot: Slot,
}

/// A recipe, one of its variations, and where it looks. Without a facing it stands as drawn.
pub type BuildingId = (String, u32, Option<art::Facing>);

#[derive(Default)]
pub struct Atlas {
    pages: Vec<Texture2D>,
    /// Next free place on the last page: x, y, and the height of the current row.
    pen: (i32, i32, i32),
    tiles: HashMap<Key, Slot>,
    /// By recipe, variation and facing.
    buildings: HashMap<BuildingId, Vec<Slice>>,
    /// Models of whole cities, by their place in the region.
    models: HashMap<(i32, i32), Slot>,
}

impl Atlas {
    /// Forgets every sprite. They are generated again when needed.
    pub fn clear(&mut self) {
        self.pages.clear();
        self.pen = (0, 0, 0);
        self.tiles.clear();
        self.buildings.clear();
        self.models.clear();
    }

    pub fn page(&self, index: usize) -> &Texture2D {
        &self.pages[index]
    }

    pub fn tile(&mut self, rl: &mut RaylibHandle, thread: &RaylibThread, style: &Style, key: Key) -> Slot {
        if let Some(slot) = self.tiles.get(&key) {
            return *slot;
        }
        let sprite = match key {
            Key::Grass(seed, slope) => art::grass(style, seed, slope),
            Key::Trees(seed, slope) => art::trees(style, seed, slope),
            Key::Water(north, west, frame, shaded) => art::water(style, north, west, frame, shaded),
            Key::Road(tile, seed, slope) => art::road(style, tile, seed, slope),
            Key::Foundation(heights, drops) => art::foundation(style, heights, drops),
            Key::Bridge(tile, near) => art::bridge(style, tile, near),
            Key::Tunnel(kind, inward, near) => art::tunnel(style, kind, inward, near),
            Key::Sign(along_x, linked, near) => art::gantry(style, along_x, linked, near),
            Key::Vehicle(kind, facing) => art::vehicle(style, kind, facing),
            Key::Boat(kind, facing) => art::boat(style, kind, facing),
            Key::Edge(side, is_water, heights) => art::edge(style, side, is_water, heights),
            Key::Marker(slope) => art::marker(slope),
            Key::Shade(slope) => art::shade(slope),
            Key::Flame(frame) => art::flame(style, frame),
            Key::Tornado(frame) => art::tornado(style, frame),
            Key::Rubble(road, on_water, seed, slope) => art::rubble(style, road, on_water, seed, slope),
            Key::Icon(icon) => art::icon(style, icon),
            Key::Logo => crate::logo::sprite(style),
        };
        let slot = self.store(rl, thread, &sprite);
        self.tiles.insert(key, slot);
        slot
    }

    /// The slices of one variation, sorted from back to front. `id` names `recipe`.
    pub fn building(
        &mut self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        style: &Style,
        recipe: &Recipe,
        (key, seed, facing): BuildingId,
    ) -> &[Slice] {
        let id = (key, seed % VARIATIONS, facing);
        if !self.buildings.contains_key(&id) {
            let sprites = art::render_building(recipe, style, id.1, facing);
            self.keep(rl, thread, id.clone(), &sprites);
        }
        &self.buildings[&id]
    }

    pub fn is_empty(&self) -> bool {
        self.buildings.is_empty()
    }

    /// Generates many buildings at once, on every core. Without this, the first frame and every
    /// change of style would freeze for a moment.
    pub fn prepare(
        &mut self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        style: &Style,
        library: &BTreeMap<String, Recipe>,
        wanted: impl Iterator<Item = BuildingId>,
    ) {
        let mut ids: Vec<BuildingId> =
            wanted.map(|(key, seed, facing)| (key, seed % VARIATIONS, facing)).collect();
        ids.sort();
        ids.dedup();
        ids.retain(|id| library.contains_key(&id.0) && !self.buildings.contains_key(id));
        if ids.is_empty() {
            return;
        }
        let next = AtomicUsize::new(0);
        let work = || {
            let mut done = Vec::new();
            while let Some(id) = ids.get(next.fetch_add(1, Ordering::Relaxed)) {
                done.push((id.clone(), art::render_building(&library[&id.0], style, id.1, id.2)));
            }
            done
        };
        let workers = available_parallelism().map_or(4, |n| n.get());
        let finished: Vec<_> = scope(|s| {
            let workers: Vec<_> = (0..workers).map(|_| s.spawn(work)).collect();
            workers.into_iter().flat_map(|w| w.join().expect("rendering does not panic")).collect()
        });
        for (id, sprites) in finished {
            self.keep(rl, thread, id, &sprites);
        }
    }

    fn keep(&mut self, rl: &mut RaylibHandle, thread: &RaylibThread, id: BuildingId, sprites: &[TileSprite]) {
        let slices = sprites
            .iter()
            .map(|s| Slice { x: s.x, y: s.y, slot: self.store(rl, thread, &s.sprite) })
            .collect();
        self.buildings.insert(id, slices);
    }

    /// The model of a city. Painting it again reuses its space, so all models have one size.
    pub fn model(
        &mut self,
        rl: &mut RaylibHandle,
        thread: &RaylibThread,
        plot: (i32, i32),
        again: bool,
        paint: impl FnOnce() -> Sprite,
    ) -> Slot {
        match self.models.get(&plot).copied() {
            Some(slot) if !again => slot,
            Some(slot) => {
                let place =
                    Rectangle::new(slot.x as f32, slot.y as f32, slot.width as f32, slot.height as f32);
                self.pages[slot.page].update_texture_rec(place, &paint().pixels).expect("the same size");
                slot
            }
            None => {
                let slot = self.store(rl, thread, &paint());
                self.models.insert(plot, slot);
                slot
            }
        }
    }

    fn store(&mut self, rl: &mut RaylibHandle, thread: &RaylibThread, sprite: &Sprite) -> Slot {
        // One empty pixel around each sprite keeps neighbours from bleeding in.
        let (width, height) = (sprite.width + 1, sprite.height + 1);
        assert!(width <= PAGE && height <= PAGE, "recipe limits keep sprites smaller than a page");
        if self.pen.0 + width > PAGE {
            self.pen = (0, self.pen.1 + self.pen.2, 0);
        }
        if self.pages.is_empty() || self.pen.1 + height > PAGE {
            let blank = Image::gen_image_color(PAGE, PAGE, Color::BLANK);
            let page = rl.load_texture_from_image(thread, &blank).expect("graphics memory");
            self.pages.push(page);
            self.pen = (0, 0, 0);
        }
        let (x, y, row) = self.pen;
        let page = self.pages.len() - 1;
        let place = Rectangle::new(x as f32, y as f32, sprite.width as f32, sprite.height as f32);
        self.pages[page].update_texture_rec(place, &sprite.pixels).expect("fits on the page");
        self.pen = (x + width, y, row.max(height));
        Slot { page, x, y, width: sprite.width, height: sprite.height, left: sprite.left, top: sprite.top }
    }
}
