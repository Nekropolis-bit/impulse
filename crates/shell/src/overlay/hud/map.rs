//! What the overlay adds to the map's pin settings: the live camera, and the way to see them change in the game.

use gpui_kit::{
    App, Context, Entity, IntoElement, Render, Window,
    component::{h_flex, v_flex},
    div,
    prelude::*,
    px,
};
use i18n::{Arg, Key};
use model::CanvasEvent;
use tweak_ui::{
    Radius, Role, Text, tokens,
    widgets::{Edge, Press, Shade, Size, Variant, WithTip, bar, button, icon, setting_row, spinner, text, tip},
};

use crate::{
    library::Library,
    overlay::{Layer, in_game::InGameEvent, world::Eye},
    run::Runs,
    settings::Settings,
    trainer::Trainers,
    ui::{
        assets::Icon,
        key, redraw_on,
        text::{t, tf},
        tweaks::{INSET, explained},
    },
};

/// As high as the readout.
const SIGN: f32 = 28.;

/// SEE IN THE GAME, and back: only while pins stand there.
pub(super) struct Look {
    layer: Entity<Layer>,
    eye: Entity<Eye>,
    settings: Entity<Settings>,
}

impl Look {
    pub fn new(layer: Entity<Layer>, eye: &Entity<Eye>, settings: &Entity<Settings>, cx: &mut Context<Self>) -> Self {
        redraw_on(&[&layer, eye, settings], cx);
        // The sidebar it is in shows what works in the game as it runs (`InGame::inside`).
        let in_game = layer.read(cx).in_game.clone();
        cx.subscribe(&in_game, |_, _, event: &InGameEvent, cx| {
            if !matches!(event, InGameEvent::Canvas(CanvasEvent::Input { .. })) {
                cx.notify();
            }
        })
        .detach();
        Self { layer, eye: eye.clone(), settings: settings.clone() }
    }
}

impl Render for Look {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layer = self.layer.read(cx);
        let peeking = layer.peeking();
        let (label, role) = if peeking { (key::WORLD_LOOK_BACK, Role::Accent) } else { (key::WORLD_LOOK, Role::Neutral) };
        let stand = layer.is_over() && self.eye.read(cx).sees() && self.settings.read(cx).prefs().world.on;
        if !peeking && !stand {
            return div().hidden();
        }
        div().pt(tokens(cx).u(1.)).child(
            button("world-look", t(cx, label), Variant::Outline, role, Size::Sm, cx)
                .w_full()
                .on_press(cx.listener(move |look, _, _, cx| look.layer.update(cx, |layer, cx| layer.peek(!peeking, cx)))),
        )
    }
}

pub(super) struct Camera {
    eye: Entity<Eye>,
    library: Entity<Library>,
    runs: Entity<Runs>,
    trainers: Entity<Trainers>,
    settings: Entity<Settings>,
}

impl Camera {
    pub fn new(
        eye: Entity<Eye>,
        library: &Entity<Library>,
        runs: &Entity<Runs>,
        trainers: &Entity<Trainers>,
        settings: &Entity<Settings>,
        cx: &mut Context<Self>,
    ) -> Self {
        redraw_on(&[&eye, library, runs, trainers, settings], cx);
        Self { eye, library: library.clone(), runs: runs.clone(), trainers: trainers.clone(), settings: settings.clone() }
    }

    /// Of the game on screen.
    fn state(&self, cx: &App) -> Key {
        let live = self.runs.read(cx).live_game();
        if live == self.library.read(cx).opened().map(|game| &game.id) { self.eye.read(cx).camera(cx) } else { key::OVERLAY_WORLD_WAITS }
    }
}

/// `None`: nothing to look for it in.
fn role(state: Key) -> Option<Role> {
    match state {
        key::OVERLAY_WORLD_SEES => Some(Role::Accent),
        key::OVERLAY_WORLD_LOOKS => Some(Role::Warning),
        key::OVERLAY_WORLD_UNFOUND => Some(Role::Danger),
        _ => None,
    }
}

impl Render for Camera {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let live = self.runs.read(cx).live_game();
        let game = self.library.read(cx).opened().map(|game| &game.id);
        let eye = self.eye.read(cx);
        let finds = game == live && eye.finds(cx);
        if !finds && !self.settings.read(cx).prefs().world.on {
            return div().hidden();
        }
        let tk = tokens(cx);
        let state = self.state(cx);
        let lamp = role(state).map_or(tk.color.text_4, |role| tk.color.tone(role).base);
        let told = eye
            .behind()
            .filter(|_| finds && eye.places(cx) && game.is_some_and(|id| self.trainers.read(cx).game_profile(id).behind.is_none()));
        let status = v_flex().min_w_0().child(explained(state, key::WORLD_FIND_HELP, cx)).children(told.map(|n| {
            let distance = tf(cx, key::OVERLAY_WORLD_BEHIND_TOLD, &[("n", Arg::Num(n.round().into()))]);
            text(Text::Meta, distance, cx).text_color(tk.color.text_3)
        }));
        let status = h_flex().min_w_0().gap(tk.u(2.)).child(Shade::Solid(lamp).square(7.)).child(status);
        let find = div().flex_none().when(finds, |place| {
            place.child(
                button("world-camera", t(cx, key::OVERLAY_WORLD_FIND), Variant::Outline, Role::Neutral, Size::Sm, cx)
                    .on_press(cx.listener(|camera, _, _, cx| camera.eye.update(cx, |eye, cx| eye.find(cx)))),
            )
        });
        bar(Edge::Top, cx).flex_none().px(tk.u(INSET)).py(tk.u(1.5)).child(setting_row(status, find, cx))
    }
}

/// The camera's state as an icon, beside the map's readout.
pub(super) struct Sign(Entity<Camera>);

impl Sign {
    pub fn new(camera: Entity<Camera>, cx: &mut Context<Self>) -> Self {
        redraw_on(&[&camera], cx);
        Self(camera)
    }
}

impl Render for Sign {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.0.read(cx).state(cx);
        let chip = div().id("world-sign");
        let Some(role) = role(state) else { return chip.hidden().into_any_element() };
        let tk = tokens(cx);
        let tone = tk.color.tone(role);
        let looks = state == key::OVERLAY_WORLD_LOOKS;
        chip.relative()
            .flex()
            .items_center()
            .justify_center()
            .size(px(SIGN))
            .rounded(tk.radius(Radius::Base))
            .border_1()
            .border_color(tone.edge)
            .bg(tk.color.scrim)
            .child(icon(Icon::Camera.path(), if looks { 11. } else { 14. }, tone.ink))
            .when(looks, |chip| chip.child(spinner(Icon::Loader.path(), 22., tone.ink, cx).absolute()))
            .occlude()
            .tip(tip(t(cx, state)))
            .into_any_element()
    }
}
