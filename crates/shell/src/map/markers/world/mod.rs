//! Pins as they stand in the game's own world, for the game and for the examples in the settings alike.

mod art;
mod figure;
pub mod lettering;
mod words;

use client::map::world::{Names, Settings};
use gpui_kit::{Hsla, rgb};

use super::{rgb_u32, symbol::MarkerPalette};
pub(super) use art::{Art, On};
pub use art::{LabelAt, head};
pub use figure::{Drawn, Figure, Label, Piece, above};
pub use words::{Line, UNDER, Word, height};

/// Of all games, whatever the theme: over a game's picture.
pub(super) const PALETTE: MarkerPalette = MarkerPalette { dark: 0x080b12, light: 0xffffff, accent: 0x74ffe0 };

/// Of the same hue, no darker than light is: a map may have black for a color.
pub fn light(color: u32) -> u32 {
    let color: Hsla = rgb(color).into();
    rgb_u32(Hsla { l: color.l.max(0.85 - 0.25 * color.s), ..color })
}

/// Of the radius: farther a pin is a dot.
const FAR: f64 = 0.6;
/// Metres. Nearer a pin is as large as it gets by itself.
const NEAR: f64 = 20.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Detail {
    Dot,
    Small,
    Full,
    Tracked,
    Aimed,
}

/// By what a pin's look follows from the settings.
#[derive(Clone, Copy)]
pub struct Pose {
    /// Metres.
    pub distance: f64,
    pub tracked: bool,
    pub aimed: bool,
    /// How many it stands for.
    pub count: usize,
    /// Next to others of its place.
    pub parted: bool,
}

impl Pose {
    pub fn named(&self, now: &Settings) -> bool {
        match now.names {
            _ if self.aimed => true,
            // Side by side, their names would lie on each other.
            _ if self.parted => LabelAt::of(now.style) == LabelAt::Beside,
            _ if self.tracked => true,
            Names::Sights => false,
            Names::Near => self.distance <= NEAR && self.count == 1,
            Names::All => true,
        }
    }

    /// Whether its label tells no more than how far it is.
    pub fn brief(&self, now: &Settings) -> bool {
        now.brief && !self.aimed && !self.tracked
    }

    /// Whether the body of `Settings::solid` stands under it.
    pub fn stands(&self, now: &Settings) -> bool {
        now.solid.is_some() && (self.tracked || !self.far(now))
    }

    fn far(&self, now: &Settings) -> bool {
        now.dynamic && self.distance > NEAR.max(FAR * f64::from(now.radius))
    }

    pub fn detail(&self, now: &Settings) -> Detail {
        let least = match LabelAt::of(now.style) {
            _ if self.count > 1 || self.parted => Detail::Full,
            // A dot begins no flag.
            LabelAt::Beside if self.named(now) => Detail::Small,
            _ => Detail::Dot,
        };
        match self.distance {
            _ if self.aimed => Detail::Aimed,
            _ if self.tracked => Detail::Tracked,
            near if near <= NEAR || !now.dynamic => Detail::Full,
            _ if self.far(now) => least,
            _ => least.max(Detail::Small),
        }
    }
}

#[cfg(test)]
mod tests {
    use client::map::world::Style;
    use model::Solid;

    use super::*;

    const ALONE: Pose = Pose { distance: 90., tracked: false, aimed: false, count: 1, parted: false };

    #[test]
    fn far_pins_are_dots_unless_all_look_near_they_stand_for_more_or_are_sought() {
        let settings = |radius| Settings { radius, ..Settings::default() };
        let alone = |distance, radius| Pose { distance, ..ALONE }.detail(&settings(radius));
        assert_eq!([20., 21., 60., 61.].map(|far| alone(far, 100)), [Detail::Full, Detail::Small, Detail::Small, Detail::Dot]);
        assert_eq!([30., 31.].map(|far| alone(far, 50)), [Detail::Small, Detail::Dot]);
        assert_eq!([20., 21.].map(|far| alone(far, 25)), [Detail::Full, Detail::Dot]);
        let sought = [
            Pose { count: 2, ..ALONE },
            Pose { parted: true, ..ALONE },
            Pose { tracked: true, ..ALONE },
            Pose { tracked: true, aimed: true, ..ALONE },
        ];
        let details = [Detail::Full, Detail::Full, Detail::Tracked, Detail::Aimed];
        assert_eq!(sought.map(|pose| pose.detail(&settings(100))), details);
        let same = Settings { dynamic: false, ..settings(100) };
        assert_eq!([21., 90.].map(|distance| Pose { distance, ..ALONE }.detail(&same)), [Detail::Full; 2]);
    }

    #[test]
    fn a_body_stands_near_and_under_the_tracked_pin() {
        let settings = Settings { solid: Some(Solid::Medal), ..Settings::default() };
        let near = Pose { distance: 60., ..ALONE };
        let poses = [near, Pose { parted: true, ..near }, ALONE, Pose { count: 2, ..ALONE }, Pose { tracked: true, ..ALONE }];
        assert_eq!(poses.map(|pose| pose.stands(&settings)), [true, true, false, false, true]);
        assert!(ALONE.stands(&Settings { dynamic: false, ..settings }) && !near.stands(&Settings::default()));
    }

    #[test]
    fn light_keeps_its_hue_and_is_never_dark() {
        assert_eq!([0x000000, 0x6f6f6f, 0xc26700, 0x0041fa, 0x74ffe0].map(light), [0xd9d9d9, 0xd9d9d9, 0xff9f33, 0x3368ff, 0x74ffe0]);
    }

    #[test]
    fn a_flag_with_a_name_is_small_far_away_and_never_a_dot() {
        let flags = Settings { style: Style::Flag, names: Names::All, ..Settings::default() };
        assert_eq!([12., 40., 90.].map(|distance| Pose { distance, ..ALONE }.detail(&flags)), [Detail::Full, Detail::Small, Detail::Small]);
        assert_eq!(ALONE.detail(&Settings { names: Names::Near, ..flags }), Detail::Dot);
    }

    #[test]
    fn near_names_only_add_near_single_pins() {
        let near = Pose { distance: 12., ..ALONE };
        let named =
            |pose: Pose| [Names::Sights, Names::Near, Names::All].map(|names| pose.named(&Settings { names, ..Settings::default() }));
        assert_eq!(named(near), [false, true, true]);
        assert_eq!([named(Pose { count: 2, ..near }), named(ALONE)], [[false, false, true]; 2]);
        assert_eq!([named(Pose { tracked: true, ..ALONE }), named(Pose { aimed: true, ..ALONE })], [[true; 3]; 2]);
        let parted = Pose { parted: true, ..near };
        assert_eq!(named(parted), [false; 3]);
        assert!(parted.named(&Settings { style: Style::Flag, names: Names::Sights, ..Settings::default() }));
    }
}
