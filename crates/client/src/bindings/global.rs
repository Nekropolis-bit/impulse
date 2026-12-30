//! The app's own hotkeys, shared by every game.

use model::{
    Key, Modifiers, Trigger,
    mouse::{MBUTTON, RBUTTON, WHEEL_DOWN, WHEEL_UP},
};

const CTRL_SHIFT: Modifiers = Modifiers { control: true, shift: true, alt: false, win: false };
const NONE: Modifiers = Modifiers { control: false, shift: false, alt: false, win: false };
const RIGHT_SHIFT: u8 = 0xA1;

/// What goes on with the pins in the game: some keys act only meanwhile.
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Pinning {
    /// A place for a pin is looked for.
    pub aiming: bool,
    pub editing: bool,
    /// A pin is aimed at, and the wheel may open on it.
    pub wheel: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Global {
    Overlay,
    Minimap,
    ZoomIn,
    ZoomOut,
    Pins,
    PinHere,
    PinShot,
    PinThere,
    PinPut,
    MarkNearby,
    ShowNearby,
    TeleportNearby,
    TeleportBack,
    TrackNext,
    PinFound,
    PinTrack,
    PinTravel,
    PinEdit,
    PinWheel,
    PinLeft,
    PinRight,
    PinUp,
    PinDown,
    PinFar,
    PinNear,
    PinFast,
    PinSave,
    PinCancel,
    PinDelete,
}

impl Global {
    pub const ALL: [Global; 29] = [
        Self::Overlay,
        Self::Minimap,
        Self::ZoomIn,
        Self::ZoomOut,
        Self::Pins,
        Self::PinHere,
        Self::PinShot,
        Self::PinThere,
        Self::PinPut,
        Self::MarkNearby,
        Self::ShowNearby,
        Self::TeleportNearby,
        Self::TeleportBack,
        Self::TrackNext,
        Self::PinFound,
        Self::PinTrack,
        Self::PinTravel,
        Self::PinEdit,
        Self::PinWheel,
        Self::PinLeft,
        Self::PinRight,
        Self::PinUp,
        Self::PinDown,
        Self::PinFar,
        Self::PinNear,
        Self::PinFast,
        Self::PinSave,
        Self::PinCancel,
        Self::PinDelete,
    ];

    pub const FOCUS: [Self; 4] = [Self::PinFound, Self::PinTrack, Self::PinTravel, Self::PinEdit];
    pub const EDIT: [Self; 10] = [
        Self::PinLeft,
        Self::PinRight,
        Self::PinUp,
        Self::PinDown,
        Self::PinFar,
        Self::PinNear,
        Self::PinFast,
        Self::PinSave,
        Self::PinCancel,
        Self::PinDelete,
    ];

    /// `None`: bound only by who wants it.
    pub const fn default_key(self) -> Option<Key> {
        let letter = match self {
            Self::Overlay => b'O',
            Self::Minimap => b'M',
            Self::ZoomIn => 0xBB,
            Self::ZoomOut => 0xBD,
            Self::Pins => return None,
            Self::PinHere => b'P',
            Self::PinShot => b'S',
            Self::PinThere => b'X',
            Self::PinPut => return Some(Key::new(NONE, RBUTTON)),
            Self::MarkNearby => b'F',
            Self::ShowNearby => b'N',
            Self::TeleportNearby => b'T',
            Self::TeleportBack => b'B',
            Self::TrackNext => b'R',
            Self::PinFound => b'G',
            Self::PinTrack => b'K',
            Self::PinTravel => b'J',
            Self::PinEdit => b'E',
            Self::PinWheel => return Some(Key::new(NONE, MBUTTON)),
            Self::PinLeft => return Some(Key::new(NONE, 0x25)),
            Self::PinRight => return Some(Key::new(NONE, 0x27)),
            Self::PinUp => return Some(Key::new(NONE, 0x26)),
            Self::PinDown => return Some(Key::new(NONE, 0x28)),
            Self::PinFar => return Some(Key::new(NONE, 0x21)),
            Self::PinNear => return Some(Key::new(NONE, 0x22)),
            Self::PinFast => return Some(Key::new(NONE, 0xA0)),
            Self::PinSave => return Some(Key::new(NONE, 0x0D)),
            Self::PinCancel => return Some(Key::new(NONE, 0x1B)),
            Self::PinDelete => return Some(Key::new(NONE, 0x2E)),
        };
        Some(Key::new(CTRL_SHIFT, letter))
    }

    pub fn required(self) -> bool {
        matches!(self, Self::Overlay | Self::PinPut | Self::PinCancel)
    }

    pub fn active(self, now: Pinning) -> bool {
        match self {
            Self::PinPut => now.aiming,
            Self::PinWheel => now.wheel,
            _ => now.editing || !Self::EDIT.contains(&self),
        }
    }

    /// What fires it bound to `key`: Faster's own is Shift, of either side.
    pub fn triggers(self, key: Key) -> impl Iterator<Item = Trigger> {
        let other = (self == Self::PinFast && Some(key) == self.default_key()).then(|| Key::new(NONE, RIGHT_SHIFT));
        [key].into_iter().chain(other).map(Trigger::of)
    }

    pub(super) fn key(self, vks: impl IntoIterator<Item = u8>) -> Option<Key> {
        let vks: Vec<_> = vks.into_iter().collect();
        // Faster's is a modifier alone, which no chosen key may be.
        let default = self.default_key().filter(|key| key.vks().eq(vks.iter().copied()));
        if default.is_some() {
            default
        } else if self == Self::PinPut {
            Key::any(vks)
        } else if self == Self::PinWheel {
            // A notch cannot be held.
            Key::any(vks).filter(|key| !matches!(key.button(), Some(WHEEL_UP | WHEEL_DOWN)))
        } else if Self::EDIT.contains(&self) {
            // Plain keys work with the speed modifier. Raw mouse buttons can leak into the game.
            Key::any(vks).filter(|key| key.button().is_none() && key.vks().count() == 1)
        } else {
            Key::from_vks(vks)
        }
    }

    /// Its name in the files, kept across builds.
    pub fn name(self) -> &'static str {
        match self {
            Self::Overlay => "overlay",
            Self::Minimap => "minimap",
            Self::ZoomIn => "zoom-in",
            Self::ZoomOut => "zoom-out",
            Self::Pins => "pins",
            Self::PinHere => "pin-here",
            Self::PinShot => "pin-shot",
            Self::PinThere => "pin-there",
            Self::PinPut => "pin-put",
            Self::MarkNearby => "mark-nearby",
            Self::ShowNearby => "show-nearby",
            Self::TeleportNearby => "teleport-nearby",
            Self::TeleportBack => "teleport-back",
            Self::TrackNext => "track-next",
            Self::PinFound => "pin-found",
            Self::PinTrack => "pin-track",
            Self::PinTravel => "pin-travel",
            Self::PinEdit => "pin-edit",
            Self::PinWheel => "pin-wheel",
            Self::PinLeft => "pin-left",
            Self::PinRight => "pin-right",
            Self::PinUp => "pin-up",
            Self::PinDown => "pin-down",
            Self::PinFar => "pin-far",
            Self::PinNear => "pin-near",
            Self::PinFast => "pin-fast",
            Self::PinSave => "pin-save",
            Self::PinCancel => "pin-cancel",
            Self::PinDelete => "pin-delete",
        }
    }
}
