//! The app's own hotkeys: one set for every game, the overlay's key and the actions beside it.

use model::{Key, Modifiers, mouse::RBUTTON};

const CTRL_SHIFT: Modifiers = Modifiers { control: true, shift: true, alt: false, win: false };
const NONE: Modifiers = Modifiers { control: false, shift: false, alt: false, win: false };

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
}

impl Global {
    pub const ALL: [Global; 13] = [
        Global::Overlay,
        Global::Minimap,
        Global::ZoomIn,
        Global::ZoomOut,
        Global::PinHere,
        Global::PinShot,
        Global::PinThere,
        Global::PinPut,
        Global::MarkNearby,
        Global::ShowNearby,
        Global::TeleportNearby,
        Global::TeleportBack,
        Global::TrackNext,
    ];

    pub const fn default_key(self) -> Key {
        let letter = match self {
            Global::Overlay => b'O',
            Global::Minimap => b'M',
            // Plus and Minus of the main block.
            Global::ZoomIn => 0xBB,
            Global::ZoomOut => 0xBD,
            Global::PinHere => b'P',
            Global::PinShot => b'S',
            Global::PinThere => b'X',
            Global::PinPut => return Key::new(NONE, RBUTTON),
            Global::MarkNearby => b'F',
            Global::ShowNearby => b'N',
            Global::TeleportNearby => b'T',
            Global::TeleportBack => b'B',
            Global::TrackNext => b'R',
        };
        Key::new(CTRL_SHIFT, letter)
    }

    /// Never without a key: the only way into the overlay, and to put the pin PIN THERE shows.
    pub fn required(self) -> bool {
        matches!(self, Global::Overlay | Global::PinPut)
    }

    /// Bound only while PIN THERE is on, so it may be a lone key or a mouse button.
    pub fn passing(self) -> bool {
        self == Global::PinPut
    }

    pub(super) fn key(self, vks: impl IntoIterator<Item = u8>) -> Option<Key> {
        if self.passing() { Key::any(vks) } else { Key::from_vks(vks) }
    }

    /// Its name in the files, kept across builds.
    pub fn name(self) -> &'static str {
        match self {
            Global::Overlay => "overlay",
            Global::Minimap => "minimap",
            Global::ZoomIn => "zoom-in",
            Global::ZoomOut => "zoom-out",
            Global::PinHere => "pin-here",
            Global::PinShot => "pin-shot",
            Global::PinThere => "pin-there",
            Global::PinPut => "pin-put",
            Global::MarkNearby => "mark-nearby",
            Global::ShowNearby => "show-nearby",
            Global::TeleportNearby => "teleport-nearby",
            Global::TeleportBack => "teleport-back",
            Global::TrackNext => "track-next",
        }
    }
}
