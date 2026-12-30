//! The title screen: what can be chosen, by which key, and where it all lies on screen.

use crate::logo::SIZE as LOGO;
use crate::toolbar::Rect;

pub const WIDTH: i32 = 520;
pub const ROW: i32 = 40;
/// Space around the rows, and between the logo and the window.
const PADDING: i32 = 12;
const GAP: i32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Menu,
    /// A fresh map, or a place next door.
    New,
    Options,
}

/// What the player already has, which decides what can be chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    /// A city to continue.
    pub city: bool,
    /// A free place beside the city played last.
    pub next_door: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Continue,
    New,
    Fresh,
    NextDoor,
    Cities,
    Sandbox,
    Preview,
    Options,
    Quit,
    Style,
    Sound,
    FullScreen,
    Back,
}

impl Choice {
    pub fn name(self) -> &'static str {
        match self {
            Choice::Continue => "Continue",
            Choice::New => "New city",
            Choice::Fresh => "Fresh map",
            Choice::NextDoor => "Next door",
            Choice::Cities => "Your cities",
            Choice::Sandbox => "Sandbox",
            Choice::Preview => "Building preview",
            Choice::Options => "Options",
            Choice::Quit => "Quit",
            Choice::Style => "Style",
            Choice::Sound => "Sound",
            Choice::FullScreen => "Full screen",
            Choice::Back => "Back",
        }
    }

    /// As shown beside the name. Letters are typed, the others are keys of their own.
    pub fn key(self) -> &'static str {
        match self {
            Choice::Continue => "enter",
            Choice::New => "n",
            Choice::Fresh => "f",
            Choice::NextDoor => "n",
            Choice::Cities => "m",
            Choice::Sandbox => "s",
            Choice::Preview => "p",
            Choice::Options => "o",
            Choice::Quit => "q",
            Choice::Style => "y",
            Choice::Sound => "q",
            Choice::FullScreen => "f",
            Choice::Back => "esc",
        }
    }
}

/// What a page offers, from top to bottom. Without a city there is nothing to continue.
pub fn choices(page: Page, offer: Offer) -> Vec<Choice> {
    match page {
        Page::Menu => [
            Choice::Continue,
            Choice::New,
            Choice::Cities,
            Choice::Sandbox,
            Choice::Preview,
            Choice::Options,
            Choice::Quit,
        ]
        .into_iter()
        .filter(|c| offer.city || *c != Choice::Continue)
        .collect(),
        Page::New => [Choice::Fresh, Choice::NextDoor, Choice::Back]
            .into_iter()
            .filter(|c| offer.next_door || *c != Choice::NextDoor)
            .collect(),
        Page::Options => vec![Choice::Style, Choice::Sound, Choice::FullScreen, Choice::Back],
    }
}

/// Twice as large where it fits, with room for the window below.
pub fn logo_zoom(screen: (i32, i32)) -> i32 {
    if screen.0 >= LOGO.0 * 2 + 2 * GAP && screen.1 >= LOGO.1 * 2 + 9 * ROW + 6 * GAP { 2 } else { 1 }
}

/// Where the logo and the window go: both in the middle, together as high as they need.
pub fn layout(screen: (i32, i32), rows: usize) -> (Rect, Rect) {
    let zoom = logo_zoom(screen);
    let logo = (LOGO.0 * zoom, LOGO.1 * zoom);
    let height = rows as i32 * ROW + 2 * PADDING;
    let top = ((screen.1 - logo.1 - GAP - height) / 2).max(0);
    let logo = Rect { x: (screen.0 - logo.0) / 2, y: top, width: logo.0, height: logo.1 };
    let window = Rect { x: (screen.0 - WIDTH) / 2, y: logo.y + logo.height + GAP, width: WIDTH, height };
    (logo, window)
}

pub fn row(window: Rect, n: usize) -> Rect {
    Rect { x: window.x, y: window.y + PADDING + n as i32 * ROW, width: window.width, height: ROW }
}

pub fn choice_at(screen: (i32, i32), page: Page, offer: Offer, mouse: (i32, i32)) -> Option<Choice> {
    let choices = choices(page, offer);
    let (_, window) = layout(screen, choices.len());
    (0..choices.len()).find(|n| row(window, *n).contains(mouse)).map(|n| choices[n])
}

/// The choice behind a typed letter.
pub fn choice_for(page: Page, offer: Offer, letter: char) -> Option<Choice> {
    let typed = letter.to_string();
    choices(page, offer).into_iter().find(|c| c.key() == typed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_can_be_clicked_and_typed_on_any_screen() {
        for screen in [(640, 480), (1280, 720), (1920, 1080), (3840, 2160)] {
            let (all, none) = (Offer { city: true, next_door: true }, Offer::default());
            for (page, offer) in
                [(Page::Menu, all), (Page::Menu, none), (Page::New, all), (Page::Options, all)]
            {
                let choices = choices(page, offer);
                let (logo, window) = layout(screen, choices.len());
                assert!(
                    logo.y + logo.height <= window.y && window.y + window.height <= screen.1,
                    "{screen:?}"
                );
                for (n, choice) in choices.iter().enumerate() {
                    let found = choice_at(screen, page, offer, row(window, n).middle());
                    assert_eq!(found, Some(*choice));
                    let key = choice.key();
                    if key.len() == 1 {
                        assert_eq!(choice_for(page, offer, key.chars().next().unwrap()), Some(*choice));
                    }
                }
                let keys: Vec<_> = choices.iter().map(|c| c.key()).collect();
                assert!(keys.iter().all(|k| keys.iter().filter(|o| *o == k).count() == 1), "{keys:?}");
            }
        }
        assert_eq!(choice_at((1280, 720), Page::Menu, Offer::default(), (0, 0)), None);
    }

    #[test]
    fn there_is_nothing_to_continue_without_a_city() {
        assert!(!choices(Page::Menu, Offer::default()).contains(&Choice::Continue));
        assert_eq!(choice_for(Page::Menu, Offer::default(), 'n'), Some(Choice::New));
        let city = Offer { city: true, next_door: false };
        assert_eq!(choices(Page::New, city), [Choice::Fresh, Choice::Back], "the region is full");
    }
}
