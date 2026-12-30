//! The title screen in front of the demo town: what each choice starts, and how it looks.

use super::windows::{fill, fitting, text};
use super::*;
use crate::title::{self, Choice, Offer};
use crate::toolbar::Rect;

/// How far the camera drifts from the middle of town, in pixels of the art.
const DRIFT: (f32, f32) = (240.0, 60.0);
/// Seconds for one round, slow enough to read the menu in peace.
const ROUND: f64 = 150.0;

impl Game {
    pub(super) fn update_title(&mut self, rl: &mut RaylibHandle, page: Page, screen: (i32, i32)) {
        use KeyboardKey::*;
        let turn = self.clock * std::f64::consts::TAU / ROUND;
        self.camera.x = self.drift.0 + DRIFT.0 * turn.sin() as f32;
        self.camera.y = self.drift.1 + DRIFT.1 * (2.0 * turn).sin() as f32;

        let (offer, can_continue) = (self.title_offer(), self.latest.is_some());
        while let Some(letter) = rl.get_char_pressed() {
            if let Some(choice) = title::choice_for(page, offer, letter) {
                self.pick(choice);
                return;
            }
        }
        let enter = rl.is_key_pressed(KEY_ENTER) || rl.is_key_pressed(KEY_KP_ENTER);
        if enter && page == Page::Menu && can_continue {
            return self.pick(Choice::Continue);
        }
        // Back to where the player came from: the menu, or the city that was just left.
        if rl.is_key_pressed(KEY_ESCAPE) {
            match page {
                Page::Options | Page::New => return self.pick(Choice::Back),
                Page::Menu if can_continue => return self.pick(Choice::Continue),
                Page::Menu => {}
            }
        }
        let mouse = rl.get_mouse_position();
        self.mouse = if rl.is_cursor_on_screen() { (mouse.x as i32, mouse.y as i32) } else { (-1, -1) };
        if rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT) {
            self.click(screen);
        }
    }

    /// The choice under the mouse, on the title screen itself.
    pub(super) fn pointed_choice(&self, screen: (i32, i32)) -> Option<Choice> {
        let page = self.title.filter(|_| !self.preview && !self.in_region)?;
        title::choice_at(screen, page, self.title_offer(), self.mouse)
    }

    pub(super) fn title_offer(&self) -> Offer {
        Offer { city: self.latest.is_some(), next_door: self.regions.next_door().is_some() }
    }

    pub(super) fn pick(&mut self, choice: Choice) {
        self.hear(Sound::Click);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as u32);
        let start = match choice {
            Choice::Continue => Start::Continue,
            // With no city yet, there is nothing to be next to.
            Choice::New if self.title_offer().next_door => return self.title = Some(Page::New),
            Choice::New | Choice::Fresh => Start::Fresh,
            Choice::NextDoor => Start::NextDoor,
            Choice::Sandbox => Start::Sandbox,
            Choice::Cities => return self.open_region(),
            Choice::Preview => return self.preview = true,
            Choice::Options => return self.title = Some(Page::Options),
            Choice::Back => return self.title = Some(Page::Menu),
            Choice::Quit => return self.quit = true,
            Choice::Style => return self.next_style(),
            Choice::Sound => return self.muted = !self.muted,
            Choice::FullScreen => return self.full_screen = !self.full_screen,
        };
        if let Err(why) = self.begin(start, now) {
            self.say(why);
        }
    }

    /// What a choice is set to, or where it leads, beside its name.
    fn detail(&self, choice: Choice) -> String {
        let switch = |on: bool| if on { "on" } else { "off" }.to_string();
        match choice {
            Choice::Continue => self.latest.clone().unwrap_or_default(),
            Choice::Fresh => "a region of its own".into(),
            Choice::NextDoor => match self.regions.latest() {
                Some(site) => format!("beside {}", site.city.name()),
                None => String::new(),
            },
            Choice::Style => self.style().name.clone(),
            Choice::Sound => switch(!self.muted),
            Choice::FullScreen => switch(self.full_screen),
            _ => String::new(),
        }
    }

    pub(super) fn draw_title(&self, art: &mut Art, screen: (i32, i32), items: &mut Vec<Item>) {
        let Some(page) = self.title else { return };
        let style = self.style();
        let interface = &style.interface;
        let choices = title::choices(page, self.title_offer());
        let (logo, window) = title::layout(screen, choices.len());

        // The houses of the logo would get lost among those of the town.
        let plate = Rect { x: logo.x - 24, y: logo.y, width: logo.width + 48, height: logo.height };
        items.push(fill(plate, faded(interface.background, 215)));
        let slot = art.tile(style, Key::Logo);
        let zoom = title::logo_zoom(screen) as f32;
        items.push(Item::Sprite { slot, x: logo.x, y: logo.y, zoom, tint: Color::WHITE });

        let border =
            Rect { x: window.x - 1, y: window.y - 1, width: window.width + 2, height: window.height + 2 };
        items.push(fill(border, color(interface.muted)));
        items.push(fill(window, color(interface.background)));
        let pointed = self.pointed_choice(screen);
        for (n, choice) in choices.into_iter().enumerate() {
            let row = title::row(window, n);
            if pointed == Some(choice) {
                items.push(fill(row, faded(interface.muted, 70)));
            }
            let y = row.y + (row.height - TEXT) / 2 + 1;
            let key = choice.key();
            let key_x = row.x + row.width - 20 - art.rl.measure_text(key, TEXT);
            items.push(text(key, key_x, y, interface.accent));
            items.push(text(choice.name(), row.x + 20, y, interface.foreground));
            let detail_x = row.x + 40 + art.rl.measure_text(choice.name(), TEXT);
            let detail = fitting(art.rl, &self.detail(choice), key_x - detail_x - 16);
            items.push(text(&detail, detail_x, y, interface.muted));
        }

        if let Some((message, _)) = &self.notice {
            let width = art.rl.measure_text(message, TEXT) + 24;
            let at = Rect { x: (screen.0 - width) / 2, y: window.y + window.height + 16, width, height: 30 };
            items.push(fill(at, faded(interface.background, 235)));
            items.push(text(message, at.x + 12, at.y + 5, interface.warning));
        }
        let version = format!("version {}", env!("CARGO_PKG_VERSION"));
        let width = art.rl.measure_text(&version, TEXT) + 24;
        let at = Rect { x: screen.0 - width, y: screen.1 - 30, width, height: 30 };
        items.push(fill(at, faded(interface.background, 215)));
        items.push(text(&version, at.x + 12, at.y + 5, interface.muted));
    }
}
