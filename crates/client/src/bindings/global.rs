//! The app's own hotkeys, shared by every game.

use model::{Key, Modifiers, Trigger, mouse::RBUTTON};

const CTRL_SHIFT: Modifiers = Modifiers { control: true, shift: true, alt: false, win: false };
const NONE: Modifiers = Modifiers { control: false, shift: false, alt: false, win: false };
const RIGHT_SHIFT: u8 = 0xA1;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Global {
    Overlay,
    Minimap,
    ZoomIn,
    ZoomOut,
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
    pub const ALL: [Global; 27] = [
        Self::Overlay,
        Self::Minimap,
        Self::ZoomIn,
        Self::ZoomOut,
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

    pub const fn default_key(self) -> Key {
        let letter = match self {
            Self::Overlay => b'O',
            Self::Minimap => b'M',
            Self::ZoomIn => 0xBB,
            Self::ZoomOut => 0xBD,
            Self::PinHere => b'P',
            Self::PinShot => b'S',
            Self::PinThere => b'X',
            Self::PinPut => return Key::new(NONE, RBUTTON),
            Self::MarkNearby => b'F',
            Self::ShowNearby => b'N',
            Self::TeleportNearby => b'T',
            Self::TeleportBack => b'B',
            Self::TrackNext => b'R',
            Self::PinFound => b'G',
            Self::PinTrack => b'K',
            Self::PinTravel => b'J',
            Self::PinEdit => b'E',
            Self::PinLeft => return Key::new(NONE, 0x25),
            Self::PinRight => return Key::new(NONE, 0x27),
            Self::PinUp => return Key::new(NONE, 0x26),
            Self::PinDown => return Key::new(NONE, 0x28),
            Self::PinFar => return Key::new(NONE, 0x21),
            Self::PinNear => return Key::new(NONE, 0x22),
            Self::PinFast => return Key::new(NONE, 0xA0),
            Self::PinSave => return Key::new(NONE, 0x0D),
            Self::PinCancel => return Key::new(NONE, 0x1B),
            Self::PinDelete => return Key::new(NONE, 0x2E),
        };
        Key::new(CTRL_SHIFT, letter)
    }

    pub fn required(self) -> bool {
        matches!(self, Self::Overlay | Self::PinPut | Self::PinCancel)
    }

    pub fn active(self, aiming: bool, editing: bool) -> bool {
        if self == Self::PinPut {
            aiming
        } else if Self::EDIT.contains(&self) {
            editing
        } else {
            true
        }
    }

    /// What fires it bound to `key`: Faster's own is Shift, of either side.
    pub fn triggers(self, key: Key) -> impl Iterator<Item = Trigger> {
        let other = (self == Self::PinFast && key == self.default_key()).then(|| Key::new(NONE, RIGHT_SHIFT));
        [key].into_iter().chain(other).map(Trigger::of)
    }

    pub(super) fn key(self, vks: impl IntoIterator<Item = u8>) -> Option<Key> {
        let vks: Vec<_> = vks.into_iter().collect();
        if self.default_key().vks().eq(vks.iter().copied()) {
            // Faster's is a modifier alone, which no chosen key may be.
            Some(self.default_key())
        } else if self == Self::PinPut {
            Key::any(vks)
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
