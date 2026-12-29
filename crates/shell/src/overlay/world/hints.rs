//! Keycaps travel with the point. A rebound key gets a new atlas part, never an overwrite.

use client::{
    bindings::Global,
    map::{Place, state::pack_of, world::Settings},
};
use gpui_kit::App;
use model::{Sprite, WorldMark};

use super::{
    Layer,
    atlas::{Atlas, Key, Part},
    label,
};
use crate::{
    hotkeys::{caption, key_text},
    map::Standing,
    ui::{key, text::t},
};

pub(super) struct Hints<'a> {
    pub layer: &'a Layer,
    pub settings: Settings,
    pub writable: bool,
    pub editing: bool,
    pub confirming: bool,
    pub ring: bool,
}

impl Hints<'_> {
    fn offered(&self, pin: &Standing, action: Global) -> bool {
        if self.confirming && action == Global::PinDelete {
            return true;
        }
        let settings = self.settings;
        settings.hints
            && match action {
                Global::PinFound => settings.found && self.writable && !pin.found,
                Global::PinTrack => settings.track && (!pin.found || pin.tracked),
                Global::PinTravel => settings.teleport && pin.teleport,
                Global::PinEdit => settings.edit && self.writable && matches!(&pin.place, Place::Mine(id) if pack_of(id).is_none()),
                _ => true,
            }
    }

    pub fn draw(&self, pin: &Standing, at: [f32; 3], atlas: &mut Atlas, scale: f32, marks: &mut Vec<WorldMark>, cx: &App) {
        let mut show = |Part { corner, size }, left: f32, top: f32| {
            let anchor = [(-left).round() as i16, (-top).round() as i16];
            marks.push(WorldMark { at, sprite: Sprite { corner, size, anchor } });
        };
        if let Some(part) = atlas.part(Key::Corners(self.editing), || label::corners(self.editing, scale, cx)) {
            show(part, -27. * scale, -21. * scale - pin.tip.1 as f32 * 0.535);
        }
        let actions = if self.editing && self.layer.aiming {
            &[Global::PinPut, Global::PinCancel][..]
        } else if self.editing {
            &Global::EDIT[..]
        } else {
            &Global::FOCUS[..]
        };
        let mut rows = Vec::new();
        let ring = (self.editing && self.ring && !self.layer.aiming).then_some(Global::PinThere);
        for action in actions.iter().copied().chain(ring) {
            if !self.offered(pin, action) {
                continue;
            }
            let Some(bound) = self.layer.key(action) else { continue };
            let message = match action {
                Global::PinTrack if pin.tracked => key::MAP_ROUTE_STOP,
                Global::PinDelete if self.confirming => key::WORLD_CONFIRM,
                _ => caption(action),
            };
            if let Some(part) = atlas.part(Key::Hint(bound, message), || {
                label::hint(&key_text(Some(bound)), &t(cx, message), action == Global::PinDelete, scale, cx)
            }) {
                rows.push(part);
            }
        }
        let columns = if self.editing { 2 } else { 1 };
        let mut top = -32. * scale;
        for row in rows.chunks(columns) {
            let mut left = 32. * scale;
            for &part in row {
                show(part, left, top);
                left += f32::from(part.size[0]) + 3. * scale;
            }
            top += 28. * scale;
        }
    }
}
