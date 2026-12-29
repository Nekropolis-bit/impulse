//! Which of a map's pins stand in the game's own world.

use model::{Frame, Point};
use serde::{Deserialize, Serialize};

use super::nearby::squared;

/// What the user may pick for `Settings::radius`, in metres.
pub const RADII: [u16; 6] = [25, 50, 100, 200, 400, 800];

/// What the user may pick for `Settings::most`: more hide the game, and the overlay draws 1024 marks, six or so a pin.
pub const MOST: [u8; 5] = [10, 20, 30, 50, 100];

/// What the user may pick for `GameProfile::aim`, in hundredths of the picture's height.
pub const AIMS: [u8; 7] = [0, 5, 10, 15, 20, 25, 30];

/// What the user may pick for `GameProfile::behind`, in metres; 0: as the camera's own way round the player tells.
pub const BEHIND: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Style {
    #[default]
    Medal,
    Diamond,
    Flag,
}

/// One for all games.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub on: bool,
    /// Metres, one of `RADII`; the tracked pin shows from any distance.
    pub radius: u16,
    /// Pins at once, one of `MOST`, the nearest; the tracked one is beyond them.
    pub most: u8,
    /// Pins whose height the map does not tell stand too, at the player's: all the user put on the map by hand.
    pub heightless: bool,
    pub style: Style,
    pub labels: bool,
    pub hints: bool,
    pub found: bool,
    pub track: bool,
    pub teleport: bool,
    pub edit: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            on: true,
            radius: 100,
            most: 30,
            heightless: false,
            style: Style::Medal,
            labels: true,
            hints: true,
            found: true,
            track: true,
            teleport: true,
            edit: true,
        }
    }
}

impl Settings {
    pub fn reach(&self, frame: &Frame) -> f64 {
        frame.span(self.radius.into())
    }
}

/// The `most` nearest of `pins` within `reach` of `here`, nearest first; `keep` is asked only of those that could be among them.
pub fn closest<T>(here: Point, reach: f64, most: usize, pins: impl IntoIterator<Item = (Point, T)>, keep: impl Fn(&T) -> bool) -> Vec<T> {
    let distance = |(at, pin): (Point, T)| Some((squared(at, here), pin)).filter(|(distance, _)| *distance <= reach * reach);
    let mut near: Vec<_> = pins.into_iter().filter_map(distance).collect();
    near.sort_by(|(a, _), (b, _)| a.total_cmp(b));
    near.into_iter().map(|(_, pin)| pin).filter(keep).take(most).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_maps_keep_density_and_gain_hints() {
        let old: Settings = serde_json::from_str(r#"{"on":false,"radius":400,"most":10,"heightless":true}"#).unwrap();
        assert_eq!(old, Settings { on: false, radius: 400, most: 10, heightless: true, ..Settings::default() });
        let changed = Settings { hints: false, style: Style::Flag, ..old };
        assert_eq!(serde_json::from_str::<Settings>(&serde_json::to_string(&changed).unwrap()).unwrap(), changed);
    }

    #[test]
    fn the_nearest_that_show_stand_in_order() {
        let here = Point { x: 0.5, y: 0.5 };
        let pins = |count: u32| (0..count).rev().map(|n| (Point { x: 0.5 + f64::from(n) * 1e-4, y: 0.5 }, n));
        assert_eq!(closest(here, 4.5e-4, 9, pins(9), |n| n % 2 == 0), [0, 2, 4]);
        assert_eq!(closest(here, 1., 30, pins(99), |_| true), (0..30).collect::<Vec<_>>());
    }
}
