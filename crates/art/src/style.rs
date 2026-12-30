//! Styles: the colours and materials every recipe is painted with.

use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;

use crate::facing::Facing;
use crate::speckle;
use crate::terrain::RoadTile;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Darker below 1, lighter above. Shadows lean blue, which keeps dark sides from going muddy.
    pub fn lit(self, light: f32) -> Self {
        let channel = |c: u8, cool: f32| {
            let c = c as f32;
            let out = if light <= 1.0 {
                c * (light + (1.0 - light) * cool)
            } else {
                c + (255.0 - c) * (light - 1.0)
            };
            out.round().clamp(0.0, 255.0) as u8
        };
        Self(channel(self.0, 0.0), channel(self.1, 0.05), channel(self.2, 0.22))
    }

    pub fn mix(self, other: Self, amount: f32) -> Self {
        let channel = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * amount).round() as u8;
        Self(channel(self.0, other.0), channel(self.1, other.1), channel(self.2, other.2))
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        text.strip_prefix('#')
            .filter(|hex| hex.len() == 6 && hex.is_ascii())
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .map(|v| Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
            .ok_or_else(|| serde::de::Error::custom(format!("\"{text}\" is not a colour like #a1b2c3")))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Texture {
    #[default]
    Plain,
    Bricks,
    Planks,
    /// Horizontal rows, for roofs.
    Tiles,
    /// Vertical ribs, for sheet metal.
    Ribs,
    /// Large joints, for concrete and paving.
    Slabs,
    Leaves,
    Grass,
    Gravel,
    /// A glass curtain wall.
    Glass,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Material {
    /// One is chosen for each building.
    pub colors: Vec<Rgb>,
    #[serde(default)]
    pub texture: Texture,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interface {
    pub background: Rgb,
    pub foreground: Rgb,
    pub muted: Rgb,
    pub accent: Rgb,
    pub warning: Rgb,
    pub residential: Rgb,
    pub commercial: Rgb,
    pub industrial: Rgb,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Land {
    pub grass: Rgb,
    pub earth: Rgb,
    pub water: Rgb,
    pub foam: Rgb,
    pub asphalt: Rgb,
    pub paint: Rgb,
    pub pavement: Rgb,
    pub bridge: Rgb,
    /// Cables, arches and railings.
    pub steel: Rgb,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Vehicles {
    pub cars: Vec<Rgb>,
    pub bus: Rgb,
    pub cargo: Rgb,
    pub glass: Rgb,
    pub shadow: Rgb,
    pub headlight: Rgb,
    pub taillight: Rgb,
    /// Fire engines, police cars and ambulances.
    pub fire: Rgb,
    pub police: Rgb,
    pub ambulance: Rgb,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Windows {
    pub glass: Vec<Rgb>,
    pub frame: Rgb,
    pub door: Rgb,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    pub name: String,
    /// Units per floor.
    pub floor: f32,
    pub interface: Interface,
    pub land: Land,
    pub windows: Windows,
    pub vehicles: Vehicles,
    pub materials: BTreeMap<String, Material>,
}

/// Every style must provide these, so that any recipe works with any style.
pub const MATERIALS: [&str; 17] = [
    "accent", "asphalt", "blue", "brick", "concrete", "earth", "glass", "grass", "leaves", "metal",
    "pavement", "plaster", "red", "roof", "trunk", "white", "wood",
];

impl Style {
    pub fn parse(text: &str) -> Result<Self, String> {
        let style: Style = toml::from_str(text).map_err(|e| e.to_string())?;
        crate::check_name(&style.name)?;
        if !(5.0..=16.0).contains(&style.floor) {
            return Err("floor must be between 5 and 16".into());
        }
        if style.windows.glass.is_empty() {
            return Err("windows.glass needs at least one colour".into());
        }
        if style.vehicles.cars.is_empty() {
            return Err("vehicles.cars needs at least one colour".into());
        }
        for name in MATERIALS {
            if !style.materials.contains_key(name) {
                return Err(format!("material \"{name}\" is missing"));
            }
        }
        match style.materials.iter().find(|(_, m)| m.colors.is_empty()) {
            Some((name, _)) => Err(format!("material \"{name}\" needs at least one colour")),
            None => Ok(style),
        }
    }

    /// The paint for a material. One building always gets the same shade of it.
    pub(crate) fn paint(&self, material: &str, seed: u32) -> Option<Paint> {
        let found = self.materials.get(material)?;
        let name = material.bytes().fold(7, |h: i32, b| h.wrapping_mul(31).wrapping_add(b as i32));
        let pick = speckle(name, 0, seed) * found.colors.len() as f32;
        let color = found.colors[(pick as usize).min(found.colors.len() - 1)];
        Some(Paint { texture: found.texture, ..Paint::plain(color) })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowPattern {
    #[default]
    None,
    /// Evenly spaced windows on every floor.
    Grid,
    /// Wider spacing, for houses.
    Sparse,
    /// Unbroken bands of glass.
    Bands,
    /// Tall narrow windows running the full height.
    Tall,
    /// Shop windows on the ground floor, a grid above.
    Shopfront,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Door {
    #[default]
    None,
    /// On the lower left wall.
    Left,
    /// On the lower right wall.
    Right,
}

impl Door {
    /// The wall it is on, as the recipe draws the building.
    pub fn wall(self) -> Option<Facing> {
        match self {
            Door::None => None,
            Door::Left => Some(Facing::South),
            Door::Right => Some(Facing::East),
        }
    }
}

/// A material ready to use: one colour, plus what is drawn on it.
#[derive(Clone, Debug)]
pub struct Paint {
    pub color: Rgb,
    pub texture: Texture,
    pub windows: WindowPattern,
    /// The wall with a door, if any. It turns with the building.
    pub door: Option<Facing>,
    /// Draw a raised edge around a flat roof.
    pub rim: bool,
    /// Draw a road on top.
    pub road: Option<RoadTile>,
}

impl Paint {
    pub fn plain(color: Rgb) -> Self {
        let (texture, windows) = (Texture::Plain, WindowPattern::None);
        Self { color, texture, windows, door: None, rim: false, road: None }
    }
}
