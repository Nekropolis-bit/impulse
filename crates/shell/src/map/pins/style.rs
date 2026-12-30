//! The gallery of how a pin may look in the game.

use client::map::world::{Settings, Style};
use gpui_kit::{App, Window, div, prelude::*, px};
use i18n::Key;
use tweak_ui::{
    Radius, tokens,
    widgets::{RadioGroup, RadioLook, radio_group},
};

use super::{
    Pins,
    preview::{examples, ground, laid},
};
use crate::{
    map::{
        Detail, Figure, Label, LabelAt,
        markers::{Look, Marker},
    },
    ui::{key, text::t},
};

/// Room for the highest.
const HEIGHT: f32 = 50.;
/// For the name on a flag.
const ROOM: u16 = 44;

fn name(style: Style) -> Key {
    match style {
        Style::Round => key::WORLD_STYLE_ROUND,
        Style::Flag => key::WORLD_STYLE_FLAG,
        Style::Icon => key::WORLD_STYLE_ICON,
        Style::Diamond => key::WORLD_STYLE_DIAMOND,
    }
}

impl Pins {
    pub(super) fn styles(&mut self, now: Settings, window: &Window, cx: &App) -> RadioGroup {
        let tk = tokens(cx);
        let board = self.board.read(cx);
        let (fill, face, _) = examples(board).first().copied().unwrap_or((0x7ce6ab, None, ""));
        let marker = Marker { fill, look: Look::Plain, found: false, level: None };
        let pictures = Style::ALL.map(|style| {
            // A flag is told from the rest by what goes on from its marker.
            let label = (LabelAt::of(style) == LabelAt::Beside).then(|| Label {
                name: Some((t(cx, key::WORLD_CAMP), None)),
                room: ROOM,
                distance: 12.,
            });
            let figure = Figure { style, detail: Detail::Small, marker, icon: board.icon(face, cx), count: 1, label };
            let pin = self.images.figure(&figure, window.scale_factor(), cx);
            let ground = div()
                .w_full()
                .h(px(HEIGHT))
                .flex()
                .items_center()
                .justify_center()
                .rounded_t((tk.radius(Radius::Base) - px(1.)).max(px(0.)))
                .bg(ground(cx));
            ground.children(pin.map(|pin| laid(pin, window).0))
        });
        let at = Style::ALL.iter().position(|&style| style == now.style).unwrap_or(0);
        let set = self.change(|world, at: usize| world.style = Style::ALL[at]);
        let looks =
            radio_group("world-style", t(cx, key::WORLD_STYLE), Style::ALL.map(|style| t(cx, name(style))), at, move |at, _, cx| {
                set(at, cx)
            });
        let looks = looks.look(RadioLook::Tiles(4)).pictures(pictures);
        looks.pb(tk.u(1.))
    }
}
