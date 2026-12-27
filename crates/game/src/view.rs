//! Ways to look at the map: what is good and bad about each place, as colours.

use omarcity_art::{Rgb, Style};
use omarcity_sim::{City, Cover, Ground, Pos};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Traffic,
    Pollution,
    Crime,
    Value,
}

impl View {
    pub const ALL: [View; 4] = [View::Traffic, View::Pollution, View::Crime, View::Value];

    /// The view after this one, and none after the last.
    pub fn after(view: Option<View>) -> Option<View> {
        View::ALL.get(view.map_or(0, |v| v as usize + 1)).copied()
    }

    pub fn name(self) -> &'static str {
        ["Traffic", "Pollution", "Crime", "Land value"][self as usize]
    }

    /// What the two ends of the scale mean.
    pub fn scale(self) -> (&'static str, &'static str) {
        match self {
            View::Traffic => ("free", "jammed"),
            View::Pollution => ("clean", "smoke"),
            View::Crime => ("safe", "unsafe"),
            View::Value => ("cheap", "dear"),
        }
    }

    /// Where a place is on the scale, from 0 to 1. `None` where there is nothing to say.
    pub fn at(self, city: &City, p: Pos) -> Option<f32> {
        let tile = city.tile(p)?;
        let land = tile.ground == Ground::Grass;
        match self {
            View::Traffic => (tile.cover == Cover::Road).then(|| (city.traffic(p) / 1.4).min(1.0)),
            View::Pollution => Some(city.pollution(p)).filter(|v| *v > 0.03),
            View::Crime => Some(city.crime(p)).filter(|v| land && *v > 0.03),
            View::Value => land.then(|| city.land_value(p)),
        }
    }

    /// The colour of a place on the scale, and how strongly it covers the map. Worse places are also
    /// more solid, so the views do not depend on telling red from green.
    pub fn shade(self, style: &Style, value: f32) -> (Rgb, u8) {
        let interface = &style.interface;
        let bad = if self == View::Value { 1.0 - value } else { value };
        let (from, to, t) = if bad < 0.5 {
            (interface.residential, interface.industrial, bad * 2.0)
        } else {
            (interface.industrial, interface.warning, bad * 2.0 - 1.0)
        };
        let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        let tint = Rgb(mix(from.0, to.0), mix(from.1, to.1), mix(from.2, to.2));
        let cover = match self {
            View::Traffic => 170.0 + 60.0 * bad,
            View::Value => 150.0,
            _ => 80.0 + 130.0 * bad,
        };
        (tint, cover as u8)
    }

    /// The value of one place in words.
    pub fn describe(self, city: &City, p: Pos) -> Option<String> {
        self.at(city, p)?;
        let percent = |v: f32| format!("{:.0}%", v * 100.0);
        Some(match self {
            View::Traffic => format!("road {} full", percent(city.traffic(p))),
            View::Pollution => format!("pollution {}", percent(city.pollution(p))),
            View::Crime => format!("crime {}", percent(city.crime(p))),
            View::Value => format!("land value {}", percent(city.land_value(p))),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn views_follow_each_other_and_end() {
        let mut view = None;
        for expected in View::ALL {
            view = View::after(view);
            assert_eq!(view, Some(expected));
        }
        assert_eq!(View::after(view), None);
    }

    #[test]
    fn worse_is_closer_to_the_warning_colour() {
        let style = Style::parse(include_str!("../../../styles/classic.toml")).unwrap();
        assert_eq!(View::Crime.shade(&style, 1.0).0, style.interface.warning);
        assert_eq!(View::Value.shade(&style, 0.0).0, style.interface.warning);
        assert_eq!(View::Traffic.shade(&style, 0.0).0, style.interface.residential);
    }
}
