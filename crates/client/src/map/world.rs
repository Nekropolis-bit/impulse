//! Which of a map's pins stand in the game's own world.

use model::{Frame, Point};
use serde::{Deserialize, Serialize};

use crate::bindings::Global;

/// What the user may pick for `Settings::radius`, in metres.
pub const RADII: [u16; 6] = [25, 50, 100, 200, 400, 800];

/// What the user may pick for `Settings::most`: more hide the game, and the overlay draws 1024 marks, six or so a pin.
pub const MOST: [u8; 5] = [10, 20, 30, 50, 100];

/// What the user may pick for `Settings::size`.
pub const SIZES: [u8; 4] = [75, 100, 125, 150];

/// What the user may pick for `GameProfile::aim`, in hundredths of the picture's height.
pub const AIMS: [u8; 7] = [0, 5, 10, 15, 20, 25, 30];

/// What the user may pick for `GameProfile::behind`, in metres; 0: as the camera's own way round the player tells.
pub const BEHIND: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// Which pins have a label; the tracked one and the one aimed at always do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Names {
    Sights,
    #[default]
    Near,
    All,
}

/// What tells the actions on the pin aimed at; their keys work with any.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Help {
    Off,
    #[default]
    Bar,
    /// Only inside the game: over it, the bar.
    Wheel,
}

/// How a pin looks in the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Style {
    #[default]
    Round,
    /// The icon begins it, then come the name, the group and how far it is.
    Flag,
    /// The icon alone.
    Icon,
    Diamond,
}

impl Style {
    pub const ALL: [Self; 4] = [Self::Round, Self::Flag, Self::Icon, Self::Diamond];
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
    /// In percent, one of `SIZES`: of a pin and its label.
    pub size: u8,
    /// Farther pins are smaller, the farthest dots; else all look as those near.
    pub dynamic: bool,
    /// Pins that lie one way stand as one.
    pub grouping: bool,
    /// Pins behind something in the game are faint. Only inside the game.
    pub walls: bool,
    pub names: Names,
    /// Labels tell only how far the pins are, but for those that always have one.
    pub brief: bool,
    pub help: Help,
    /// The bar shows only while the modifiers its keys take are held. Below, which it tells.
    pub hold: bool,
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
            style: Style::Round,
            size: 100,
            dynamic: true,
            grouping: true,
            walls: true,
            names: Names::Near,
            brief: false,
            help: Help::Bar,
            hold: true,
            found: true,
            track: true,
            teleport: true,
            edit: true,
        }
    }
}

impl Settings {
    /// Of a pin's own size.
    pub fn share(&self) -> f32 {
        f32::from(self.size) / 100.
    }

    /// Whether the bar tells `key`, one of `Global::FOCUS`.
    pub fn tells(mut self, key: Global) -> bool {
        self.telling(key).is_some_and(|on| *on)
    }

    pub fn telling(&mut self, key: Global) -> Option<&mut bool> {
        match key {
            Global::PinFound => Some(&mut self.found),
            Global::PinTrack => Some(&mut self.track),
            Global::PinTravel => Some(&mut self.teleport),
            Global::PinEdit => Some(&mut self.edit),
            _ => None,
        }
    }
}

/// Those of `pins` within `Settings::radius` of `here`, the `most` nearest, nearest first; `keep` is asked only of those that
/// could be among them.
pub fn closest<T>(
    frame: &Frame,
    here: Point,
    settings: &Settings,
    pins: impl IntoIterator<Item = (Point, T)>,
    keep: impl Fn(&T) -> bool,
) -> Vec<T> {
    let (radius, most) = (f64::from(settings.radius), settings.most.min(100).into());
    let distance = |(at, pin): (Point, T)| Some((frame.apart_squared(here, at), pin)).filter(|(far, _)| *far <= radius * radius);
    let mut near: Vec<_> = pins.into_iter().filter_map(distance).collect();
    near.sort_by(|(a, _), (b, _)| a.total_cmp(b));
    near.into_iter().map(|(_, pin)| pin).filter(keep).take(most).collect()
}

/// Metres. The pins around change little while the player goes no farther.
const STILL: f64 = 1.;

/// What was chosen around the player and `by` what: choosing looks at every pin of the map.
pub struct Around<K, T>(Option<(Point, K, Vec<T>)>);

impl<K, T> Default for Around<K, T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<K: PartialEq, T> Around<K, T> {
    /// The pins changed.
    pub fn forget(&mut self) {
        self.0 = None;
    }

    pub fn chosen(&mut self, frame: &Frame, here: Point, by: K, choose: impl FnOnce() -> Vec<T>) -> &[T] {
        let kept = self.0.take().filter(|(at, was, _)| *was == by && frame.apart(*at, here) < STILL);
        &self.0.insert(kept.unwrap_or_else(|| (here, by, choose()))).2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_maps_keep_density_and_gain_the_bar() {
        let old: Settings = serde_json::from_str(r#"{"on":false,"radius":400,"most":10,"heightless":true}"#).unwrap();
        assert_eq!(old, Settings { on: false, radius: 400, most: 10, heightless: true, ..Settings::default() });
        let changed = Settings { help: Help::Wheel, names: Names::All, ..old };
        assert_eq!(serde_json::from_str::<Settings>(&serde_json::to_string(&changed).unwrap()).unwrap(), changed);
    }

    #[test]
    fn the_nearest_that_show_stand_in_order() {
        let frame = Frame::straight([0, 1, 2], Point { x: 0.5, y: 0.5 }, (1e-4, -1e-4));
        let here = frame.to_map([0.; 3]);
        let pins = |count: u32| (0..count).rev().map(|n| (frame.to_map([f64::from(n), 0., 0.]), n));
        let settings = |radius, most| Settings { radius, most, ..Settings::default() };
        assert_eq!(closest(&frame, here, &settings(5, 9), pins(9), |n| n % 2 == 0), [0, 2, 4]);
        assert_eq!(closest(&frame, here, &settings(100, 30), pins(99), |_| true), (0..30).collect::<Vec<_>>());
    }

    #[test]
    fn the_pins_are_looked_through_anew_only_for_a_step_another_choice_or_other_pins() {
        let frame = Frame::straight([0, 1, 2], Point { x: 0.5, y: 0.5 }, (1e-4, -1e-4));
        let (mut around, mut looks) = (Around::default(), 0);
        for (x, by, forget, told) in
            [(0., 'a', false, 1), (0.6, 'a', false, 1), (1.2, 'a', false, 2), (1.2, 'b', false, 3), (1.2, 'b', true, 4)]
        {
            if forget {
                around.forget();
            }
            around.chosen(&frame, frame.to_map([x, 0., 0.]), by, || {
                looks += 1;
                vec![0]
            });
            assert_eq!(looks, told, "{x} {by}");
        }
    }

    #[test]
    fn unequal_axes_neither_cut_nor_reorder_the_pins() {
        for turn in [0., 0.7] {
            let frame = Frame { turn, ..Frame::straight([2, 0, 1], Point { x: 0.5, y: 0.25 }, (0.001, -0.002)) };
            let pins = [([0., 0., 80.], 'x'), ([60., 0., 0.], 'y'), ([110., 0., 0.], 'f')].map(|(at, pin)| (frame.to_map(at), pin));
            assert_eq!(closest(&frame, frame.to_map([0.; 3]), &Settings::default(), pins, |_| true), ['y', 'x']);
        }
    }
}
