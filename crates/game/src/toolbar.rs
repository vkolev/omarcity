//! The row of buttons along the top. Every button also has a key.

use omarcity_art::Icon;
use omarcity_sim::Use;

/// Side of a button.
pub const BUTTON: i32 = 44;
const EDGE: i32 = 4;
/// Space between two groups.
const GAP: i32 = 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub fn contains(&self, (x, y): (i32, i32)) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }

    pub fn middle(&self) -> (i32, i32) {
        (self.x + self.width / 2, self.y + self.height / 2)
    }
}

/// Roads or buildings that are picked from the same window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shelf {
    Roads,
    Services,
    Government,
    Culture,
    Landmarks,
    Parks,
    /// Only in a sandbox.
    Everything,
}

impl Shelf {
    pub const ALL: [Shelf; 7] = [
        Shelf::Roads,
        Shelf::Services,
        Shelf::Government,
        Shelf::Culture,
        Shelf::Landmarks,
        Shelf::Parks,
        Shelf::Everything,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Shelf::Roads => "r",
            Shelf::Services => "4 to 7",
            Shelf::Government => "8",
            Shelf::Culture => "9",
            Shelf::Landmarks => "k",
            Shelf::Parks => "0",
            Shelf::Everything => "n",
        }
    }

    pub fn of(purpose: Use) -> Self {
        match purpose {
            Use::Service(_) => Shelf::Services,
            Use::Government => Shelf::Government,
            Use::Culture => Shelf::Culture,
            Use::Landmark(_) => Shelf::Landmarks,
            Use::Civic => Shelf::Parks,
            Use::Residential | Use::Commercial | Use::Industrial => Shelf::Everything,
        }
    }

    pub fn holds(self, purpose: Use) -> bool {
        self == Shelf::Everything || self == Shelf::of(purpose)
    }

    pub fn name(self) -> &'static str {
        match self {
            Shelf::Roads => "Roads",
            Shelf::Services => "Services",
            Shelf::Government => "Government",
            Shelf::Culture => "Culture",
            Shelf::Landmarks => "Landmarks",
            Shelf::Parks => "Parks",
            Shelf::Everything => "Every building",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// Saves and goes to the title screen.
    Menu,
    Pause,
    Speed,
    Region,
    Statistics,
    Tunnel,
    Zone(Use),
    Shelf(Shelf),
    /// Raises land, or lowers it.
    Land(bool),
    Trees,
    Bulldoze,
    Views,
    SeeThrough,
    Sound,
    Help,
}

const GROUPS: [&[Button]; 7] = [
    &[Button::Menu],
    &[Button::Pause, Button::Speed],
    &[Button::Region, Button::Statistics],
    &[
        Button::Shelf(Shelf::Roads),
        Button::Tunnel,
        Button::Zone(Use::Residential),
        Button::Zone(Use::Commercial),
        Button::Zone(Use::Industrial),
    ],
    &[
        Button::Shelf(Shelf::Services),
        Button::Shelf(Shelf::Government),
        Button::Shelf(Shelf::Culture),
        Button::Shelf(Shelf::Landmarks),
        Button::Shelf(Shelf::Parks),
        Button::Shelf(Shelf::Everything),
    ],
    &[Button::Land(true), Button::Land(false), Button::Trees, Button::Bulldoze],
    &[Button::Views, Button::SeeThrough, Button::Sound, Button::Help],
];

impl Button {
    /// What the button does, and its key.
    pub fn label(self) -> (&'static str, &'static str) {
        match self {
            Button::Menu => ("Main menu", "esc"),
            Button::Pause => ("Pause", "space"),
            Button::Speed => ("Speed", "f"),
            Button::Region => ("All your cities", "m"),
            Button::Statistics => ("Statistics", "g"),
            Button::Tunnel => ("Tunnel", "u"),
            Button::Zone(Use::Residential) => ("Homes", "1"),
            Button::Zone(Use::Commercial) => ("Shops and offices", "2"),
            Button::Zone(_) => ("Industry", "3"),
            Button::Shelf(shelf) => (shelf.name(), shelf.key()),
            Button::Land(true) => ("Raise land", "h"),
            Button::Land(false) => ("Lower land", "l"),
            Button::Trees => ("Plant trees", "t"),
            Button::Bulldoze => ("Bulldoze", "b"),
            Button::Views => ("Traffic, pollution, crime, land value", "o"),
            Button::SeeThrough => ("See through buildings", "x"),
            Button::Sound => ("Sound", "q"),
            Button::Help => ("Keys", "?"),
        }
    }

    pub fn icon(self, paused: bool, speed: usize, muted: bool) -> Icon {
        match self {
            Button::Menu => Icon::Menu,
            Button::Pause if paused => Icon::Play,
            Button::Pause => Icon::Pause,
            Button::Speed => Icon::Speed(speed as u8),
            Button::Region => Icon::Map,
            Button::Statistics => Icon::Chart,
            Button::Tunnel => Icon::Tunnel,
            Button::Zone(Use::Residential) => Icon::Homes,
            Button::Zone(Use::Commercial) => Icon::Shops,
            Button::Zone(_) => Icon::Industry,
            Button::Shelf(Shelf::Roads) => Icon::Road,
            Button::Shelf(Shelf::Services) => Icon::Services,
            Button::Shelf(Shelf::Government) => Icon::Government,
            Button::Shelf(Shelf::Culture) => Icon::Culture,
            Button::Shelf(Shelf::Landmarks) => Icon::Landmarks,
            Button::Shelf(Shelf::Parks) => Icon::Parks,
            Button::Shelf(Shelf::Everything) => Icon::Everything,
            Button::Land(up) => Icon::Land(up),
            Button::Trees => Icon::Trees,
            Button::Bulldoze => Icon::Bulldozer,
            Button::Views => Icon::Views,
            Button::SeeThrough => Icon::SeeThrough,
            Button::Sound => Icon::Sound(!muted),
            Button::Help => Icon::Help,
        }
    }
}

/// Where every button is. A narrow window gets more rows, and whole groups move together if they fit.
pub fn buttons(width: i32, sandbox: bool) -> Vec<(Button, Rect)> {
    let mut placed = Vec::new();
    let (mut x, mut y) = (EDGE, EDGE);
    for group in GROUPS {
        let group: Vec<Button> =
            group.iter().copied().filter(|b| sandbox || *b != Button::Shelf(Shelf::Everything)).collect();
        if x > EDGE && x + group.len() as i32 * BUTTON + EDGE > width {
            (x, y) = (EDGE, y + BUTTON + EDGE);
        }
        for button in group {
            if x > EDGE && x + BUTTON + EDGE > width {
                (x, y) = (EDGE, y + BUTTON + EDGE);
            }
            placed.push((button, Rect { x, y, width: BUTTON, height: BUTTON }));
            x += BUTTON;
        }
        x += GAP;
    }
    placed
}

pub fn height(width: i32, sandbox: bool) -> i32 {
    buttons(width, sandbox).last().map_or(0, |(_, r)| r.y + r.height) + EDGE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_never_overlap_or_leave_the_window() {
        for width in [320, 500, 683, 800, 1280, 2560] {
            for sandbox in [false, true] {
                let all = buttons(width, sandbox);
                assert_eq!(all.len(), 23 + sandbox as usize);
                let bottom = height(width, sandbox);
                for (i, (_, r)) in all.iter().enumerate() {
                    assert!(r.x >= 0 && r.x + r.width <= width && r.y + r.height <= bottom);
                    let (x, y) = (r.x + r.width - 1, r.y);
                    assert_eq!(all.iter().filter(|(_, o)| o.contains((x, y))).count(), 1, "button {i}");
                }
            }
        }
        assert_eq!(height(1280, true), BUTTON + 2 * EDGE, "one row on a normal screen");
    }
}
