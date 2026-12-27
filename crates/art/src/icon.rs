//! Pictures for the buttons. Things in the city are drawn like the city, only smaller. Everything
//! else is a flat sign.

use crate::geometry::{Bounds, Solid};
use crate::recipe::{pine, tree};
use crate::render::{Scene, Sprite, canvas};
use crate::style::{Paint, Rgb, Style};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Pause,
    Play,
    /// How many arrows, from 1 to 3.
    Speed(u8),
    Map,
    Chart,
    Road,
    Landmarks,
    Homes,
    Shops,
    Industry,
    Services,
    Government,
    Culture,
    Parks,
    Everything,
    Tunnel,
    Trees,
    Bulldozer,
    /// Raises land, or lowers it.
    Land(bool),
    /// A loudspeaker, with waves while the sound is on.
    Sound(bool),
    SeeThrough,
    /// Colours over the map.
    Views,
    Help,
    /// The title screen.
    Menu,
}

/// Icons fit in a square of this many pixels, with their middle at 0, 0.
pub const ICON: i32 = 36;
/// Half the ground an icon stands on, in units.
const HALF: f32 = 8.0;

pub fn icon(style: &Style, icon: Icon) -> Sprite {
    if let Some(sprite) = sign(style, icon) {
        return sprite;
    }
    let mut solids = Vec::new();
    let mut ground = style.land.pavement;
    let paint = |name: &str| style.paint(name, 0).expect("every style has the standard materials");
    let place =
        |x: [f32; 2], y: [f32; 2], z: [f32; 2]| Bounds { min: [x[0], y[0], z[0]], max: [x[1], y[1], z[1]] };
    let block = |x, y, z, wall: Paint, top: Paint| Solid::cuboid(place(x, y, z), wall, top);
    let plain = |color: Rgb| (Paint::plain(color), Paint::plain(color));
    match icon {
        Icon::Homes => {
            ground = style.land.grass;
            solids.push(block([-5.0, 5.0], [-5.0, 4.0], [0.0, 7.0], paint("plaster"), paint("plaster")));
            let roof = place([-6.0, 6.0], [-6.0, 5.0], [7.0, 13.0]);
            solids.push(Solid::gable(roof, paint("plaster"), paint("roof"), true));
            let (wall, top) = plain(style.windows.door);
            solids.push(block([-1.5, 1.0], [4.0, 4.6], [0.0, 5.0], wall, top));
        }
        Icon::Shops => {
            let (wall, top) = plain(style.interface.commercial.lit(0.75));
            solids.push(block([-6.0, 6.0], [-6.0, 4.0], [0.0, 13.0], wall, paint("concrete")));
            let (glass, _) = plain(style.vehicles.glass);
            solids.push(block([-5.0, 5.0], [4.0, 4.6], [1.0, 5.0], glass.clone(), top.clone()));
            solids.push(block([6.0, 6.6], [-5.0, 3.0], [1.0, 5.0], glass, top));
            for n in 0..6 {
                let (wall, top) = plain(style.materials[if n % 2 == 0 { "red" } else { "white" }].colors[0]);
                let x = -6.0 + 2.0 * n as f32;
                solids.push(block([x, x + 2.0], [4.0, 7.0], [5.5, 7.0], wall, top));
            }
        }
        Icon::Industry => {
            ground = style.land.asphalt;
            solids.push(block([-7.0, 7.0], [-2.0, 6.0], [0.0, 6.0], paint("brick"), paint("metal")));
            for x in [-7.0, -2.3, 2.4] {
                let roof = place([x, x + 4.6], [-2.0, 6.0], [6.0, 10.0]);
                solids.push(Solid::shed(roof, paint("brick"), paint("metal"), false));
            }
            for x in [-5.0, 1.0] {
                let stack = place([x, x + 4.0], [-7.0, -3.0], [0.0, 18.0]);
                solids.push(Solid::round(stack, paint("brick"), paint("concrete"), false));
            }
        }
        Icon::Services => {
            let (red, _) = plain(style.vehicles.fire);
            solids.push(block([-7.0, 3.0], [-6.0, 4.0], [0.0, 9.0], red.clone(), paint("concrete")));
            solids.push(block([3.0, 7.0], [-6.0, -1.0], [0.0, 17.0], red, paint("roof")));
            let (white, _) = plain(style.vehicles.ambulance);
            for x in [-6.0, -1.5] {
                let door = block([x, x + 3.5], [4.0, 4.6], [0.0, 6.0], white.clone(), white.clone());
                solids.push(door);
            }
        }
        Icon::Government => {
            let white = paint("white");
            solids.push(block([-7.0, 7.0], [-7.0, 7.0], [0.0, 1.5], white.clone(), white.clone()));
            solids.push(block([-6.0, 6.0], [-6.0, 3.0], [1.5, 10.0], paint("concrete"), white.clone()));
            for x in [-6.0, -2.6, 0.8, 4.2] {
                let column = place([x, x + 1.8], [4.6, 6.4], [1.5, 10.0]);
                solids.push(Solid::cuboid(column, white.clone(), white.clone()));
            }
            let roof = place([-7.0, 7.0], [-7.0, 7.0], [10.0, 16.0]);
            solids.push(Solid::gable(roof, white, paint("roof"), false));
        }
        Icon::Culture => {
            // A stage: red curtains to both sides of a lit back wall.
            let (red, gold) = (Paint::plain(style.vehicles.fire), Paint::plain(style.interface.accent));
            solids.push(block([-8.0, 8.0], [-6.0, 7.0], [0.0, 2.0], paint("wood"), paint("wood")));
            solids.push(block(
                [-8.0, 8.0],
                [-6.0, -4.0],
                [2.0, 15.0],
                Paint::plain(style.vehicles.headlight),
                red.clone(),
            ));
            for x in [-8.0, 4.5] {
                solids.push(block([x, x + 3.5], [-4.0, 0.0], [2.0, 15.0], red.clone(), red.clone()));
            }
            solids.push(block([-8.0, 8.0], [-4.0, 1.0], [13.0, 17.0], gold.clone(), gold));
        }
        Icon::Parks => {
            ground = style.land.grass;
            let water = Paint::plain(style.land.water.lit(1.2));
            let basin = place([-1.0, 8.0], [-1.0, 8.0], [0.0, 1.6]);
            solids.push(Solid::round(basin, paint("concrete"), paint("concrete"), false));
            solids.push(Solid::round(place([0.0, 7.0], [0.0, 7.0], [0.0, 1.8]), water.clone(), water, false));
            tree(place([-8.0, 1.0], [-8.0, 1.0], [0.0, 16.0]), style, 3, &mut solids);
        }
        Icon::Everything => {
            for (x, y, height, name) in [
                (-7.0, -7.0, 17.0, "glass"),
                (1.0, -7.0, 9.0, "brick"),
                (-7.0, 1.0, 11.0, "plaster"),
                (1.0, 1.0, 5.0, "accent"),
            ] {
                solids.push(block([x, x + 6.0], [y, y + 6.0], [0.0, height], paint(name), paint("concrete")));
            }
        }
        Icon::Tunnel => {
            ground = style.land.asphalt;
            let grass = Paint::plain(style.land.grass);
            solids.push(block([-8.0, 8.0], [-8.0, 1.0], [0.0, 13.0], paint("concrete"), grass));
            let (stone, _) = plain(style.land.bridge.lit(1.2));
            solids.push(block([-5.5, 5.5], [1.0, 1.6], [0.0, 11.0], stone.clone(), stone));
            let (dark, _) = plain(style.vehicles.shadow.lit(0.4));
            solids.push(block([-3.8, 3.8], [1.6, 2.0], [0.0, 9.0], dark.clone(), dark));
        }
        Icon::Landmarks => {
            ground = style.land.grass;
            let (red, white) = (paint("red"), paint("white"));
            for (n, inset) in [0.0, 0.5, 1.0].into_iter().enumerate() {
                let (low, stripe) = (6.0 * n as f32, if n % 2 == 0 { &red } else { &white });
                let part = place([-4.0 + inset, 4.0 - inset], [-4.0 + inset, 4.0 - inset], [low, low + 6.0]);
                solids.push(Solid::round(part, stripe.clone(), white.clone(), false));
            }
            let lamp = Paint::plain(style.interface.accent);
            solids.push(Solid::round(
                place([-2.0, 2.0], [-2.0, 2.0], [18.0, 21.0]),
                lamp.clone(),
                lamp,
                false,
            ));
            solids.push(Solid::round(place([-3.0, 3.0], [-3.0, 3.0], [21.0, 24.0]), red.clone(), red, true));
        }
        Icon::Trees => {
            ground = style.land.grass;
            pine(place([-8.0, 0.0], [-5.0, 3.0], [0.0, 19.0]), style, 1, &mut solids);
            pine(place([0.0, 8.0], [-6.0, 2.0], [0.0, 15.0]), style, 2, &mut solids);
            pine(place([-2.0, 5.0], [1.0, 8.0], [0.0, 13.0]), style, 3, &mut solids);
        }
        Icon::Bulldozer => {
            ground = style.land.earth;
            let (dark, yellow) = (Paint::plain(style.vehicles.shadow), Paint::plain(style.vehicles.bus));
            let glass = Paint::plain(style.vehicles.glass);
            solids.push(block([-5.0, -2.5], [-7.0, 4.0], [0.0, 4.0], dark.clone(), dark.clone()));
            solids.push(block([2.5, 5.0], [-7.0, 4.0], [0.0, 4.0], dark.clone(), dark));
            solids.push(block([-3.5, 3.5], [-7.0, 4.0], [2.0, 8.0], yellow.clone(), yellow.clone()));
            solids.push(block([-3.0, 3.0], [-6.0, -1.0], [8.0, 13.0], glass, yellow));
            solids.push(block([-6.5, 6.5], [5.5, 7.0], [0.0, 6.0], paint("metal"), paint("metal")));
        }
        _ => {}
    }
    let scene = Scene { solids, style, seed: 0 };
    let half = ICON / 2;
    canvas(-half, -half, half, half, |px, py| {
        // Lower, so that there is room for what stands on the ground.
        let py = if icon == Icon::Road { py } else { py - 8 };
        let on_ground = |x: f32, y: f32| {
            if x.abs() >= HALF || y.abs() >= HALF {
                None
            } else if icon == Icon::Road {
                // Simpler than a real road, which would be too fine to recognise at this size.
                let land = &style.land;
                Some(match y.abs() {
                    y if y < 0.9 && (x + HALF).rem_euclid(5.4) < 3.2 => land.paint,
                    y if y < 5.5 => land.asphalt.lit(1.1),
                    _ => land.pavement.lit(1.1),
                })
            } else {
                Some(ground)
            }
        };
        scene.trace(px, py, on_ground).map(|hit| hit.color)
    })
}

/// Flat signs, or `None` for icons that are small scenes.
fn sign(style: &Style, icon: Icon) -> Option<Sprite> {
    let interface = &style.interface;
    let ink = interface.foreground;
    let draw = |shape: &dyn Fn(i32, i32) -> Option<Rgb>| {
        // Every point is two pixels wide, like the letters.
        canvas(-ICON / 2, -ICON / 2, ICON / 2, ICON / 2, |x, y| shape(x.div_euclid(2), y.div_euclid(2)))
    };
    let arrow = |x: i32, y: i32, tip: i32| {
        let reach = if y < 0 { -1 - y } else { y };
        (tip - 5..=tip - reach).contains(&x) && reach <= 5
    };
    let pattern = |rows: &[&str], color: Rgb| {
        let (width, height) = (rows[0].len() as i32, rows.len() as i32);
        draw(&|x, y| {
            let (x, y) = (x + width / 2, y + height / 2);
            let row = usize::try_from(y).ok().and_then(|y| rows.get(y))?;
            let letter = row.as_bytes().get(usize::try_from(x).ok()?)?;
            match letter {
                b'#' => Some(color),
                b'o' => Some(interface.accent),
                b'-' => Some(interface.muted),
                b'~' => Some(style.land.water),
                b'+' => Some(style.land.grass),
                _ => None,
            }
        })
    };
    Some(match icon {
        Icon::Pause => draw(&|x, y| {
            let bar = (-4..-1).contains(&x) || (1..4).contains(&x);
            (bar && (-5..5).contains(&y)).then_some(ink)
        }),
        Icon::Play => draw(&|x, y| arrow(x, y, 3).then_some(interface.accent)),
        Icon::Speed(speed) => draw(&|x, y| {
            let lit = |n: i32| if n < speed as i32 { ink } else { interface.muted };
            (0..3)
                .find(|n| {
                    let reach = if y < 0 { -1 - y } else { y };
                    reach < 4 && (x - (n * 6 - 7) + reach == 2 || x - (n * 6 - 7) + reach == 3)
                })
                .map(lit)
        }),
        Icon::Map => pattern(
            &[
                "################",
                "#++++++~~++++++#",
                "#+++o++~~++++++#",
                "#++ooo+~~~+++++#",
                "#+++o+++~~++o++#",
                "#+++++++~~~ooo+#",
                "#~~++++++~~~o++#",
                "#~~~~+++++~~~++#",
                "#~~~~~+++++~~~~#",
                "################",
            ],
            ink,
        ),
        Icon::Chart => pattern(
            &[
                "#............oo.",
                "#............oo.",
                "#........oo..oo.",
                "#........oo..oo.",
                "#...oo...oo..oo.",
                "#...oo...oo..oo.",
                "#...oo...oo..oo.",
                "#...oo...oo..oo.",
                "#...............",
                "################",
            ],
            ink,
        ),
        Icon::Land(true) => pattern(
            &[
                ".......oo.......",
                "......oooo......",
                ".....oooooo.....",
                ".......oo.......",
                ".......oo.......",
                "................",
                ".......++.......",
                ".....++++++.....",
                "...++++++++++...",
                ".++++++++++++++.",
                "++++++++++++++++",
            ],
            ink,
        ),
        Icon::Land(false) => pattern(
            &[
                ".......oo.......",
                ".......oo.......",
                ".....oooooo.....",
                "......oooo......",
                ".......oo.......",
                "................",
                "++............++",
                "++++........++++",
                "++++++....++++++",
                "++++++++++++++++",
                "++++++++++++++++",
            ],
            ink,
        ),
        Icon::SeeThrough => pattern(
            &[
                "....########....",
                "..##........##..",
                ".#....oooo....#.",
                "#....oo##oo....#",
                "#....oo##oo....#",
                ".#....oooo....#.",
                "..##........##..",
                "....########....",
            ],
            ink,
        ),
        Icon::Views => {
            // Three sheets over each other, like the layers of a map.
            let sheet = |x: i32, y: i32| x.abs() + 2 * y.abs() <= 8;
            draw(&|x, y| {
                [(-3, interface.accent), (0, interface.muted), (3, ink)]
                    .into_iter()
                    .find(|(middle, _)| sheet(x, y - middle))
                    .map(|(_, tint)| tint)
            })
        }
        Icon::Sound(true) => pattern(
            &[
                "....#.....#.",
                "...##..#...#",
                "######..#..#",
                "######..#..#",
                "######..#..#",
                "######..#..#",
                "...##..#...#",
                "....#.....#.",
            ],
            ink,
        ),
        Icon::Sound(false) => pattern(
            &[
                "....#.......",
                "...##.#...#.",
                "######.#.#..",
                "######..#...",
                "######..#...",
                "######.#.#..",
                "...##.#...#.",
                "....#.......",
            ],
            ink,
        ),
        Icon::Help => pattern(
            &[
                ".######.", "########", "##....##", "......##", "....###.", "...##...", "...##...",
                "........", "...##...", "...##...",
            ],
            ink,
        ),
        Icon::Menu => pattern(
            &[
                "############",
                "############",
                "............",
                "............",
                "############",
                "############",
                "............",
                "............",
                "############",
                "############",
            ],
            ink,
        ),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_fit_their_button_and_look_different() {
        use Icon::*;
        let style = Style::parse(include_str!("../../../styles/classic.toml")).unwrap();
        let all = [
            Pause,
            Play,
            Speed(1),
            Speed(2),
            Speed(3),
            Map,
            Chart,
            Road,
            Landmarks,
            Homes,
            Shops,
            Industry,
            Services,
            Government,
            Culture,
            Parks,
            Everything,
            Tunnel,
            Trees,
            Bulldozer,
            Land(true),
            Land(false),
            SeeThrough,
            Sound(true),
            Sound(false),
            Views,
            Help,
            Menu,
        ];
        let sprites = all.map(|i| icon(&style, i));
        for (i, s) in sprites.iter().enumerate() {
            assert!(s.width > 8 && s.width <= ICON && s.height > 8 && s.height <= ICON, "{:?}", all[i]);
            assert!(sprites[..i].iter().all(|other| other != s), "{:?} repeats another", all[i]);
        }
    }
}
