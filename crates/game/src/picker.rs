//! The window for choosing a building: a picture of each one, its price and what it does.

use crate::toolbar::{Rect, Shelf};

pub const WIDTH: i32 = 460;
pub const TITLE: i32 = 32;
pub const ROW: i32 = 112;
/// Width of the picture at the start of a row.
pub const PICTURE: i32 = 140;

pub struct Picker {
    pub shelf: Shelf,
    /// Top left corner.
    pub x: i32,
    pub y: i32,
    /// The first row on view.
    pub first: usize,
    /// Where on the title the mouse took hold of the window.
    held: Option<(i32, i32)>,
}

/// What a click hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Title,
    Close,
    /// Counted from the first row on view.
    Row(usize),
}

impl Picker {
    pub fn new(shelf: Shelf, x: i32, y: i32) -> Self {
        Self { shelf, x, y, first: 0, held: None }
    }

    /// Rows that fit between the bars. The rest is reached with the wheel.
    pub fn visible(&self, rows: usize, room: Rect) -> usize {
        rows.min(((room.height - TITLE) / ROW).max(1) as usize)
    }

    pub fn frame(&self, rows: usize, room: Rect) -> Rect {
        let height = TITLE + self.visible(rows, room) as i32 * ROW;
        Rect { x: self.x, y: self.y, width: WIDTH, height }
    }

    /// Moves the window back into the free space, and the rows back into the list.
    pub fn settle(&mut self, rows: usize, room: Rect) {
        let frame = self.frame(rows, room);
        self.x = self.x.min(room.x + room.width - frame.width).max(room.x);
        self.y = self.y.min(room.y + room.height - frame.height).max(room.y);
        self.first = self.first.min(rows - self.visible(rows, room));
    }

    pub fn close_button(&self) -> Rect {
        Rect { x: self.x + WIDTH - TITLE, y: self.y, width: TITLE, height: TITLE }
    }

    pub fn row(&self, n: usize) -> Rect {
        Rect { x: self.x, y: self.y + TITLE + n as i32 * ROW, width: WIDTH, height: ROW }
    }

    pub fn hit(&self, mouse: (i32, i32), rows: usize, room: Rect) -> Option<Hit> {
        if !self.frame(rows, room).contains(mouse) {
            return None;
        }
        if self.close_button().contains(mouse) {
            return Some(Hit::Close);
        }
        let row = (0..self.visible(rows, room)).find(|n| self.row(*n).contains(mouse));
        Some(row.map_or(Hit::Title, Hit::Row))
    }

    pub fn grab(&mut self, mouse: (i32, i32)) {
        self.held = Some((mouse.0 - self.x, mouse.1 - self.y));
    }

    /// Follows the mouse while the title is held.
    pub fn drag(&mut self, mouse: (i32, i32), down: bool) {
        self.held = self.held.filter(|_| down);
        if let Some((dx, dy)) = self.held {
            (self.x, self.y) = (mouse.0 - dx, mouse.1 - dy);
        }
    }

    pub fn is_held(&self) -> bool {
        self.held.is_some()
    }

    pub fn scroll(&mut self, up: bool) {
        self.first = if up { self.first.saturating_sub(1) } else { self.first + 1 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Rect = Rect { x: 0, y: 52, width: 1280, height: 636 };

    #[test]
    fn the_window_can_be_dragged_but_not_lost() {
        let mut picker = Picker::new(Shelf::Culture, 300, 52);
        assert_eq!(picker.hit((310, 60), 4, ROOM), Some(Hit::Title));
        picker.grab((310, 60));
        picker.drag((410, 160), true);
        assert_eq!((picker.x, picker.y), (400, 152));
        picker.drag((5000, -900), true);
        picker.settle(4, ROOM);
        assert_eq!((picker.x, picker.y), (1280 - WIDTH, 52));
        picker.drag((0, 0), false);
        assert_eq!(picker.x, 1280 - WIDTH, "let go");
    }

    #[test]
    fn long_lists_scroll_and_stop_at_the_end() {
        let mut picker = Picker::new(Shelf::Everything, 0, 52);
        assert_eq!(picker.visible(38, ROOM), 5);
        (0..99).for_each(|_| picker.scroll(false));
        picker.settle(38, ROOM);
        assert_eq!(picker.first, 33);
        assert_eq!(picker.hit(picker.close_button().middle(), 38, ROOM), Some(Hit::Close));
        assert_eq!(picker.hit((10, 52 + TITLE + ROW + 1), 38, ROOM), Some(Hit::Row(1)));
        assert_eq!(picker.hit((WIDTH + 1, 100), 38, ROOM), None);
    }
}
