//! Windows over the map: where they are, how they move, and what a click on one hits.

use crate::toolbar::{Rect, Shelf};
use omarcity_sim::Pos;

pub const TITLE: i32 = 32;
/// Height of the tabs under the title of the statistics.
pub const TABS: i32 = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    City,
    Life,
    Money,
    Graphs,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::City, Tab::Life, Tab::Money, Tab::Graphs];

    pub fn name(self) -> &'static str {
        ["City", "Life", "Money", "Graphs"][self as usize]
    }

    pub fn next(self) -> Tab {
        Tab::ALL[(self as usize + 1) % Tab::ALL.len()]
    }

    pub fn place(self, frame: Rect) -> Rect {
        let width = frame.width / Tab::ALL.len() as i32;
        Rect { x: frame.x + width * self as i32, y: frame.y + TITLE, width, height: TABS }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Buildings to choose from.
    Shelf(Shelf),
    Statistics(Tab),
    /// Whatever stands on this tile.
    Building(Pos),
}

pub struct Window {
    pub kind: Kind,
    /// Where the player wants the top left corner. The screen may be too small for that.
    want: (i32, i32),
    /// The first row on view, in windows with a list.
    pub first: usize,
    /// Where the mouse took hold of the title.
    held: Option<(i32, i32)>,
}

impl Window {
    pub fn new(kind: Kind, x: i32, y: i32) -> Self {
        Self { kind, want: (x, y), first: 0, held: None }
    }

    /// Where the window is: as wanted, but never outside the free space. A window at an edge stays
    /// at that edge when the screen changes.
    pub fn frame(&self, (width, height): (i32, i32), room: Rect) -> Rect {
        let x = self.want.0.min(room.x + room.width - width).max(room.x);
        let y = self.want.1.min(room.y + room.height - height).max(room.y);
        Rect { x, y, width, height }
    }

    pub fn grab(&mut self, mouse: (i32, i32), frame: Rect) {
        self.held = Some((mouse.0 - frame.x, mouse.1 - frame.y));
    }

    /// Follows the mouse while the title is held.
    pub fn drag(&mut self, mouse: (i32, i32), down: bool) {
        self.held = self.held.filter(|_| down);
        if let Some((dx, dy)) = self.held {
            self.want = (mouse.0 - dx, mouse.1 - dy);
        }
    }

    pub fn is_held(&self) -> bool {
        self.held.is_some()
    }
}

/// The corner that closes a window.
pub fn close_button(frame: Rect) -> Rect {
    Rect { x: frame.x + frame.width - TITLE, y: frame.y, width: TITLE, height: TITLE }
}

/// The part below the title.
pub fn body(frame: Rect) -> Rect {
    Rect { y: frame.y + TITLE, height: frame.height - TITLE, ..frame }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Rect = Rect { x: 0, y: 52, width: 1280, height: 636 };
    const SIZE: (i32, i32) = (320, 400);

    #[test]
    fn a_window_can_be_dragged_but_not_lost() {
        let mut window = Window::new(Kind::Statistics(Tab::City), 300, 52);
        window.grab((310, 60), window.frame(SIZE, ROOM));
        window.drag((410, 160), true);
        let frame = window.frame(SIZE, ROOM);
        assert_eq!((frame.x, frame.y), (400, 152));
        window.drag((5000, -900), true);
        window.drag((0, 0), false);
        let frame = window.frame(SIZE, ROOM);
        assert_eq!((frame.x, frame.y), (1280 - 320, 52), "stopped at the edge and was let go there");
        let wider = window.frame(SIZE, Rect { width: 1920, ..ROOM });
        assert_eq!(wider.x, 1920 - 320, "stays at the edge of a larger screen");
    }

    #[test]
    fn tabs_lie_side_by_side_below_the_title() {
        let frame = Rect { x: 10, y: 20, width: 330, height: 400 };
        for tab in Tab::ALL {
            let middle = tab.place(frame).middle();
            assert_eq!(Tab::ALL.into_iter().filter(|t| t.place(frame).contains(middle)).count(), 1);
            assert!(body(frame).contains(middle));
        }
        assert_eq!(Tab::Graphs.next(), Tab::City);
    }
}
