//! The bar of keys: the pin under the crosshair or the one being moved, and what may be done to it. Over the game its window takes no
//! input, the keys act; in the HUD a sample keeps its place.

use std::sync::Arc;

use gpui_kit::{
    Context, Entity, IntoElement, Render, RenderImage, SharedString, Window,
    component::{h_flex, v_flex},
    div, img,
    prelude::*,
    px,
};
use i18n::Arg;
use tweak_ui::{
    Text, tokens,
    widgets::{Shade, clipped, keycap, plate, text},
};

use crate::{
    overlay::world::{Sight, WorldPins},
    ui::{
        art::drop_images,
        key, redraw_on,
        text::{digits, t, tf},
    },
};

const FACE: f32 = 30.;
/// Of the longest: while a pin is moved, in two rows.
pub(in crate::overlay) const TALLEST: f32 = 116.;

pub(in crate::overlay) struct KeysBar {
    world: Entity<WorldPins>,
    docked: bool,
    // Drawn last, for its window to let go of.
    face: Option<Arc<RenderImage>>,
}

impl KeysBar {
    pub fn new(world: Entity<WorldPins>, docked: bool, cx: &mut Context<Self>) -> Self {
        redraw_on(&[&world], cx);
        Self { world, docked, face: None }
    }

    pub fn hide(&mut self, window: &mut Window) {
        drop_images(self.face.take(), window);
    }

    fn words(sight: &Sight, cx: &Context<Self>) -> (SharedString, SharedString) {
        let Some([along, up]) = sight.moved else {
            let far = tf(cx, key::OVERLAY_NEARBY_METRES, &[("n", Arg::Num(sight.distance.into()))]);
            let under = sight.group.iter().map(|group| group.to_string()).chain([far.to_string()]).collect::<Vec<_>>().join(" · ");
            return (sight.name.clone(), under.into());
        };
        let number = |n: f64, signed: bool| digits(cx, &if signed { format!("{n:+.1}") } else { format!("{n:.1}") });
        let (along, up) = (number(along, false), number(up, true));
        let under = tf(cx, key::WORLD_MOVED, &[("along", Arg::Str(&along)), ("up", Arg::Str(&up))]);
        (tf(cx, key::WORLD_MOVING, &[("name", Arg::Str(&sight.name))]), under)
    }
}

impl Render for KeysBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let world = self.world.read(cx);
        let sight = if self.docked { Some(world.sample(cx)) } else { world.sight().cloned() };
        let face = sight.as_ref().and_then(|sight| sight.face.clone());
        if face != self.face {
            drop_images(std::mem::replace(&mut self.face, face), window);
        }
        let place = div().w_full().flex().justify_center();
        let Some(sight) = sight else { return place };
        let tk = tokens(cx);
        let (name, under) = Self::words(&sight, cx);
        let head = h_flex()
            .flex_none()
            .max_w(px(260.))
            .items_center()
            .gap(tk.u(2.))
            .child(match sight.face {
                Some(face) => img(face).h(px(FACE)).flex_none().into_any_element(),
                None => Shade::Solid(tk.color.accent.base).square(FACE * 0.6).into_any_element(),
            })
            .child(
                v_flex()
                    .min_w_0()
                    .child(clipped("keys-name", Text::Name, name).min_w_0())
                    .child(text(Text::Meta, under, cx).text_color(tk.color.text_2)),
            );
        let keys = sight.keys.each.iter().map(|&(global, does, key)| {
            h_flex()
                .flex_none()
                .items_center()
                .gap(tk.u(1.5))
                .child(keycap(global.name(), sight.keys.text(key), cx))
                .child(text(Text::Label, t(cx, does), cx).text_color(tk.color.text_2))
        });
        let keys = h_flex()
            .min_w_0()
            .flex_wrap()
            .items_center()
            .gap_x(tk.u(3.))
            .gap_y(tk.u(1.5))
            .children(sight.keys.hold().map(|hold| text(Text::Meta, hold, cx).text_color(tk.color.text_2)))
            .children(keys);
        // The game shows through. Its window has no root to give it the text's color.
        let card = if self.docked { div() } else { plate(cx).bg(tk.color.scrim) };
        place.child(
            card.max_w_full()
                .flex()
                .items_center()
                .gap(tk.u(4.))
                .px(tk.u(3.))
                .py(tk.u(2.))
                .text_color(tk.color.text_1)
                .child(head)
                .when(!sight.keys.each.is_empty(), |card| card.child(div().w(px(1.)).h(px(FACE)).bg(tk.color.stroke_1)).child(keys)),
        )
    }
}
