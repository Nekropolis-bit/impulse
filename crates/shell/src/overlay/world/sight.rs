//! What the bar of keys tells: of the pin under the crosshair, or of the one being moved.

use std::sync::Arc;

use client::{
    bindings::Global,
    map::{
        Place,
        state::pack_of,
        world::{Help, Settings},
    },
};
use gpui_kit::{App, RenderImage, SharedString};
use i18n::Key as Message;
use model::{Key, Modifiers};

use super::{Layer, Painter, WorldPins};
use crate::{
    hotkeys::{caption, key_text},
    map::{LiveMap, Standing},
    ui::{key, text::t},
};

#[derive(Clone, PartialEq)]
pub(in crate::overlay) struct Sight {
    pub name: SharedString,
    pub group: Option<SharedString>,
    /// As it stands in the game; `None`: a sample.
    pub face: Option<Arc<RenderImage>>,
    /// Metres.
    pub distance: u32,
    /// Of the pin being moved: how far along the ground and up, in metres.
    pub moved: Option<[f64; 2]>,
    /// What may be done and is told.
    pub can: Vec<(Global, Message)>,
    pub keys: Keys,
}

impl Sight {
    pub(super) fn new(
        pin: &Standing,
        moved: Option<[f64; 2]>,
        (can, keys): (Vec<(Global, Message)>, Keys),
        live: &LiveMap,
        painter: &mut Painter,
        cx: &App,
    ) -> Self {
        Self {
            name: pin.name.clone(),
            group: live.group(&pin.place, cx),
            face: painter.face(pin, live, cx),
            distance: pin.distance.round() as u32,
            moved,
            can,
            keys,
        }
    }
}

/// What may be done, and by which keys.
#[derive(Clone, PartialEq)]
pub(in crate::overlay) struct Keys {
    pub each: Vec<(Global, Message, Key)>,
    /// The modifiers all of them take, told once.
    shared: Option<Modifiers>,
    held: bool,
}

impl Keys {
    pub fn new(can: impl IntoIterator<Item = (Global, Message)>, layer: &Layer, held: Modifiers) -> Self {
        let each: Vec<_> = can.into_iter().filter_map(|(global, does)| Some((global, does, layer.key(global)?))).collect();
        let shared = shared(each.iter().map(|&(.., key)| key.parts().0));
        Self { held: shared == Some(held), each, shared }
    }

    /// Whether the bar waits for them.
    pub fn wait(&self) -> bool {
        self.shared.is_some() && !self.held
    }

    /// What to hold for the keys as `text` tells them, unless it is held.
    pub fn hold(&self) -> Option<SharedString> {
        let &(.., key) = self.each.first().filter(|_| self.wait())?;
        let (whole, bare) = (key_text(Some(key)), key_text(Some(key.parts().1)));
        Some(whole.strip_suffix(&*bare)?.trim_end_matches('+').to_owned().into())
    }

    pub fn text(&self, key: Key) -> SharedString {
        key_text(Some(if self.shared.is_some() { key.parts().1 } else { key }))
    }
}

fn shared(mut each: impl Iterator<Item = Modifiers>) -> Option<Modifiers> {
    let first = each.next().filter(|first| *first != Modifiers::default())?;
    each.all(|other| other == first).then_some(first)
}

/// What may be done to `pin`, of what `settings` have told.
pub(super) fn offered(pin: &Standing, writable: bool, settings: Settings) -> Vec<(Global, Message)> {
    let (found, tracked) = (pin.marker.found, pin.tracked());
    let mine = matches!(&pin.place, Place::Mine(id) if pack_of(id).is_none());
    let find = if found { key::WORLD_UNFOUND } else { caption(Global::PinFound) };
    let track = if tracked { key::MAP_ROUTE_STOP } else { caption(Global::PinTrack) };
    let can = [
        (Global::PinFound, find, writable),
        (Global::PinTrack, track, !found || tracked),
        (Global::PinTravel, caption(Global::PinTravel), pin.teleport),
        (Global::PinEdit, caption(Global::PinEdit), writable && mine),
    ];
    let told = |global| settings.help != Help::Off && settings.tells(global);
    can.into_iter().filter(|&(global, _, can)| can && told(global)).map(|(global, does, _)| (global, does)).collect()
}

/// While a pin is moved. `ring`: PIN THERE can place it, and `aiming` it does.
pub(super) fn moving(confirming: bool, ring: bool, aiming: bool) -> Vec<(Global, Message)> {
    let delete = if confirming { key::WORLD_CONFIRM } else { caption(Global::PinDelete) };
    let keys = [
        (Global::PinPut, caption(Global::PinPut), aiming),
        (Global::PinSave, caption(Global::PinSave), !aiming),
        (Global::PinCancel, caption(Global::PinCancel), true),
        (Global::PinDelete, delete, !aiming),
        (Global::PinFast, caption(Global::PinFast), !aiming),
        (Global::PinThere, caption(Global::PinThere), ring && !aiming),
    ];
    keys.into_iter().filter(|(.., shown)| *shown).map(|(global, does, _)| (global, does)).collect()
}

impl WorldPins {
    pub fn sight(&self) -> Option<&Sight> {
        self.sight.as_ref()
    }

    /// Whether the bar shows: at once, or while what its keys share is held.
    pub fn tells_keys(&self, cx: &App) -> bool {
        let hold = self.settings.read(cx).prefs().world.hold;
        self.sight.as_ref().is_some_and(|sight| {
            let shows = !sight.keys.each.is_empty() && !(hold && sight.keys.wait());
            shows && (sight.moved.is_some() || !self.wheels(cx))
        })
    }

    /// Whether it may, any moment.
    pub fn may_tell_keys(&self, cx: &App) -> bool {
        self.pins.is_some() && self.settings.read(cx).prefs().world.help != Help::Off
    }

    /// To place the bar by, while no game shows.
    pub fn sample(&self, cx: &App) -> Sight {
        let settings = self.settings.read(cx).prefs().world;
        let can = Global::FOCUS.into_iter().filter(|global| settings.tells(*global)).map(|global| (global, caption(global)));
        Sight {
            name: t(cx, key::OVERLAY_NEARBY_SAMPLE_NAME),
            group: Some(t(cx, key::OVERLAY_NEARBY_SAMPLE_GROUP)),
            face: None,
            distance: 24,
            moved: None,
            can: Vec::new(),
            keys: Keys::new(can, self.layer.read(cx), Modifiers::default()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTRL: Modifiers = Modifiers { control: true, alt: false, shift: false, win: false };

    #[test]
    fn modifiers_are_told_once_when_all_keys_take_the_same() {
        let alt = Modifiers { alt: true, ..Modifiers::default() };
        assert_eq!(shared([CTRL, CTRL].into_iter()), Some(CTRL));
        assert_eq!(shared([CTRL, alt].into_iter()), None);
        assert_eq!(shared([Modifiers::default(); 2].into_iter()), None, "single keys, as those of a move");
        assert_eq!(shared([].into_iter()), None);
    }

    #[test]
    fn keys_wait_only_for_what_they_share() {
        let keys = |shared, held| Keys { each: vec![(Global::PinFound, key::WORLD_FOUND, Key::new(CTRL, b'G'))], shared, held };
        let told = |keys: Keys| (keys.hold().map(String::from), keys.text(Key::new(CTRL, b'G')).to_string());
        assert_eq!(told(keys(Some(CTRL), false)), (Some("CTRL".into()), "G".into()));
        assert_eq!(told(keys(Some(CTRL), true)), (None, "G".into()));
        assert_eq!(told(keys(None, false)), (None, "CTRL+G".into()));
    }
}
