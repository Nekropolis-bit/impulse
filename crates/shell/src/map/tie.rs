//! What a map needs to show the player, at the top middle of the big map: the way to tie to the game one that nothing
//! ties, and its next step.

use client::map::own::OwnMaps;
use gpui_kit::{Context, Div, Entity, FocusHandle, IntoElement, Render, Window, component::h_flex, div, prelude::*, px};
use tweak_ui::{
    Role, Text, tokens,
    widgets::{Press, Size, Variant, button, icon, icon_button, text},
};

use super::{Maps, board::Board};
use crate::ui::{assets::Icon, floating, key, redraw_on, text::t};

const WIDTH: f32 = 400.;

pub struct TieBar {
    maps: Entity<Maps>,
    board: Entity<Board>,
    // The map view's: a press here leaves it the map's keys.
    map: FocusHandle,
}

impl TieBar {
    pub fn new(maps: Entity<Maps>, map: FocusHandle, cx: &mut Context<Self>) -> Self {
        let board = maps.read(cx).board().clone();
        redraw_on(&[&maps], cx);
        redraw_on(&[&board], cx);
        Self { maps, board, map }
    }

    fn bar(&self, cx: &Context<Self>) -> Option<Div> {
        let (tk, board) = (tokens(cx), self.board.read(cx));
        let map = board.map.ready().filter(|_| board.compare().is_none())?;
        if board.running() && map.untied() {
            let tie = button("map-tie", t(cx, key::MAP_TIE), Variant::Outline, Role::Neutral, Size::Sm, cx);
            let tie = tie.on_press(cx.listener(|bar, _, window, cx| {
                window.focus(&bar.map, cx);
                bar.maps.update(cx, |maps, cx| maps.tie(cx));
            }));
            return Some(floating(cx).occlude().p(tk.u(1.)).child(tie));
        }
        let own = board.id().is_some_and(OwnMaps::holds);
        if !board.awaits_camera() || !own && map.tied_to.is_none() {
            return None;
        }
        let step = self.maps.read(cx).tie_step(cx).filter(|_| board.ties(cx).is_some());
        let words = if own { key::MAP_OWN_WAITS } else { step.unwrap_or(key::MAP_TIE_WAITS) };
        let cancel = icon_button("map-tie-cancel", t(cx, key::CANCEL), icon(Icon::Close.path(), 11., tk.color.text_3), 26., cx);
        let cancel = cancel.on_press(cx.listener(|bar, _, window, cx| {
            window.focus(&bar.map, cx);
            bar.maps.update(cx, |maps, cx| maps.untie(cx));
        }));
        let words = text(Text::Hint, t(cx, words), cx).flex_1().min_w_0().text_color(tk.color.text_2);
        let row = h_flex().occlude().max_w(px(WIDTH)).gap(tk.u(2.)).px(tk.u(3.)).py(tk.u(2.)).child(words);
        Some(floating(cx).child(row.when(!own, |row| row.child(cancel))))
    }
}

impl Render for TieBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div().flex().justify_center().children(self.bar(cx))
    }
}
