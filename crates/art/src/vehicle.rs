//! Cars, vans, trucks and buses, seen from four sides.

use crate::geometry::{Bounds, Solid};
use crate::render::{Scene, Sprite, canvas};
use crate::style::{Paint, Rgb, Style};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Vehicle {
    /// The number picks a color.
    Car(u8),
    Van(u8),
    Truck(u8),
    Bus,
    FireEngine,
    Police,
    Ambulance,
}

impl Vehicle {
    /// In units, bumper to bumper.
    pub fn length(self) -> f32 {
        match self {
            Vehicle::Car(_) => 8.0,
            Vehicle::Van(_) => 9.0,
            Vehicle::Truck(_) => 13.0,
            Vehicle::Bus => 15.0,
            Vehicle::FireEngine => 14.0,
            Vehicle::Police => 8.0,
            Vehicle::Ambulance => 10.0,
        }
    }
}

/// Directions a vehicle or boat can face.
pub(crate) const WAYS: [(f32, f32); 4] = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)];

/// A box that is part of a vehicle: from back to front, and `half` as wide to each side.
pub(crate) fn block(
    facing: u8,
    (back, front): (f32, f32),
    half: f32,
    (low, high): (f32, f32),
    wall: Rgb,
    top: Rgb,
) -> Solid {
    let forward = WAYS[facing as usize % 4];
    let sideways = (-forward.1, forward.0);
    let corner = |l: f32, w: f32| [l * forward.0 + w * sideways.0, l * forward.1 + w * sideways.1];
    let (a, b) = (corner(back, -half), corner(front, half));
    let bounds =
        Bounds { min: [a[0].min(b[0]), a[1].min(b[1]), low], max: [a[0].max(b[0]), a[1].max(b[1]), high] };
    Solid::cuboid(bounds, Paint::plain(wall), Paint::plain(top))
}

/// `facing` is 0 for +x, 1 for +y, 2 for -x and 3 for -y. The middle of the vehicle is at 0, 0.
pub fn vehicle(style: &Style, kind: Vehicle, facing: u8) -> Sprite {
    let mut solids = Vec::new();
    let mut block = |back: f32, front: f32, half: f32, low: f32, high: f32, wall: Rgb, top: Rgb| {
        solids.push(self::block(facing, (back, front), half, (low, high), wall, top));
    };
    let colors = &style.vehicles;
    let pick = |n: u8| colors.cars[n as usize % colors.cars.len()];
    let (glass, dark) = (colors.glass, colors.shadow);
    let end = kind.length() / 2.0;

    block(-end + 0.5, end - 0.5, 2.6, 0.0, 0.8, dark, dark);
    match kind {
        Vehicle::Car(n) => {
            let body = pick(n);
            block(-end, end, 2.3, 0.8, 2.8, body, body);
            block(-end + 1.5, end - 2.5, 2.0, 2.8, 4.4, glass, body);
        }
        Vehicle::Van(n) => {
            let body = pick(n);
            block(-end, end - 2.0, 2.4, 0.8, 5.6, body, body);
            block(end - 2.0, end, 2.4, 0.8, 3.0, body, body);
            block(end - 2.0, end - 0.8, 2.2, 3.0, 5.0, glass, body);
        }
        Vehicle::Truck(n) => {
            block(-end, end - 4.0, 2.6, 1.2, 7.0, colors.cargo, colors.cargo.lit(1.1));
            block(end - 3.4, end, 2.4, 0.8, 3.4, pick(n), pick(n));
            block(end - 3.4, end - 0.6, 2.3, 3.4, 5.4, glass, pick(n));
        }
        Vehicle::Bus => {
            block(-end, end, 2.6, 0.8, 3.2, colors.bus, colors.bus);
            block(-end + 0.3, end - 0.3, 2.5, 3.2, 5.2, glass, glass);
            block(-end, end, 2.6, 5.2, 6.4, colors.bus, colors.bus.lit(1.12));
        }
        Vehicle::FireEngine => {
            block(-end, end, 2.6, 0.8, 5.0, colors.fire, colors.fire);
            block(end - 2.6, end + 0.1, 2.4, 3.2, 4.6, glass, colors.fire);
            block(-end, end - 3.0, 0.9, 5.0, 6.2, colors.ambulance, colors.ambulance);
            block(end - 2.4, end - 1.4, 1.8, 5.0, 6.0, colors.police, colors.police);
        }
        Vehicle::Police => {
            block(-end, end, 2.3, 0.8, 2.8, colors.police, colors.ambulance);
            block(-end + 1.5, end - 2.5, 2.0, 2.8, 4.4, glass, colors.ambulance);
            block(-0.9, 0.1, 1.8, 4.4, 5.4, colors.taillight, colors.police);
        }
        Vehicle::Ambulance => {
            block(-end, end - 2.0, 2.5, 0.8, 6.2, colors.ambulance, colors.ambulance);
            block(-end - 0.1, end - 1.9, 2.6, 2.6, 3.6, colors.fire, colors.fire);
            block(end - 2.0, end, 2.4, 0.8, 3.0, colors.ambulance, colors.ambulance);
            block(end - 2.0, end - 0.8, 2.2, 3.0, 5.0, glass, colors.ambulance);
            block(end - 3.4, end - 2.4, 1.8, 6.2, 7.2, colors.police, colors.police);
        }
    }
    block(end, end + 0.6, 1.9, 1.4, 2.4, colors.headlight, colors.headlight);
    block(-end - 0.6, -end, 1.9, 1.4, 2.4, colors.taillight, colors.taillight);

    let scene = Scene { solids, style, seed: 0 };
    canvas(-20, -20, 20, 20, |px, py| scene.trace(px, py, |_, _| None).map(|hit| hit.color))
}
