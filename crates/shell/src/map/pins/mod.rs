//! The right sidebar. Only the aiming point and camera offset belong to one game.

mod density;
mod keys;
mod preview;
mod style;

use std::rc::Rc;

use client::{
    bindings::Global,
    library::GameId,
    map::world::{self, AIMS, BEHIND, BEHIND_WALLS, SIZES},
};
use gpui_kit::{
    AnyView, App, Context, Div, Entity, FocusHandle, Focusable, IntoElement, Render, SharedString, Window,
    component::{h_flex, v_flex},
    div,
    prelude::*,
};
use i18n::{Arg, Key};
use tweak_ui::{
    tokens,
    widgets::{Edge, bar, eyebrow, scroll_area, setting_row},
};

use super::{Board, BoardEvent, markers::Images};
use crate::{
    hotkeys::{GlobalCap, GlobalsChanged, Hotkeys, caption, hint},
    settings::Settings,
    trainer::Trainers,
    ui::{
        art::drop_images,
        key, redraw_on,
        text::{digits, t, tf},
        tweaks::{INSET, explained, info, stops, toggle},
    },
};

pub struct PinControls<'a> {
    /// Pin here and Pin here with a shot, for the map's menu.
    pub caps: [AnyView; 2],
    pub settings: &'a Entity<Settings>,
    pub trainers: &'a Entity<Trainers>,
    pub hotkeys: &'a Entity<Hotkeys>,
}

/// What shows and works in a game besides flat pins.
#[derive(Clone, Copy, Default)]
pub struct Works {
    pub inside: bool,
    pub bodies: bool,
}

type WorksIn = Rc<dyn Fn(Option<&GameId>, &App) -> Works>;

/// What only the overlay knows.
pub struct PinSlots {
    /// The way to see the pins in the game while they are set.
    pub look: AnyView,
    /// Under the settings, always in view: pins stand by it alone.
    pub camera: AnyView,
    pub works: WorksIn,
}

pub struct Pins {
    board: Entity<Board>,
    settings: Entity<Settings>,
    trainers: Entity<Trainers>,
    hotkeys: Entity<Hotkeys>,
    shows: Entity<GlobalCap>,
    caps: [Entity<GlobalCap>; 2],
    wheel: Entity<GlobalCap>,
    slots: Option<PinSlots>,
    focus: FocusHandle,
    images: Images,
}

impl Focusable for Pins {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Pins {
    pub(super) fn capturing(&self, cx: &App) -> bool {
        self.hotkeys.read(cx).capturing().is_some()
    }

    pub(super) fn new(
        board: &Entity<Board>,
        settings: &Entity<Settings>,
        trainers: &Entity<Trainers>,
        hotkeys: &Entity<Hotkeys>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        redraw_on(&[board, settings, trainers], cx);
        cx.subscribe_in(board, window, |pins, _, event: &BoardEvent, window, _| {
            if matches!(event, BoardEvent::Installed { .. }) {
                drop_images(pins.images.clear(), window);
            }
        })
        .detach();
        cx.subscribe(hotkeys, |_, _, _: &GlobalsChanged, cx| cx.notify()).detach();
        let caps = [Global::PinThere, Global::PinPut].map(|key| GlobalCap::make(key, true, hotkeys, cx));
        Self {
            board: board.clone(),
            settings: settings.clone(),
            trainers: trainers.clone(),
            hotkeys: hotkeys.clone(),
            shows: GlobalCap::make(Global::Pins, true, hotkeys, cx),
            caps,
            wheel: GlobalCap::make(Global::PinWheel, true, hotkeys, cx),
            slots: None,
            focus: cx.focus_handle(),
            images: Images::default(),
        }
    }

    pub(super) fn set_slots(&mut self, slots: PinSlots, cx: &mut Context<Self>) {
        self.slots = Some(slots);
        cx.notify();
    }

    pub(super) fn hide(&mut self, window: &mut Window) {
        drop_images(self.images.clear(), window);
    }

    fn change<T, S: Fn(&mut world::Settings, T) + 'static>(&self, set: S) -> impl Fn(T, &mut App) + use<T, S> {
        let settings = self.settings.clone();
        move |value, cx| settings.update(cx, |settings, cx| settings.edit(|prefs| set(&mut prefs.world, value), cx))
    }

    fn switch(&self, title: Key, help: Key, on: bool, set: impl Fn(&mut world::Settings, bool) + 'static, cx: &App) -> Div {
        row(title, help, toggle(title.0, t(cx, title), on, self.change(set), cx), cx)
    }

    fn size(&self, now: world::Settings, cx: &App) -> Div {
        let set = self.change(|world, size| world.size = size);
        slider(key::WORLD_SIZE, key::WORLD_SIZE_HELP, &SIZES, now.size, percent(now.size, cx), set, cx)
    }

    fn walls(&self, now: u8, cx: &App) -> Div {
        let set = self.change(|world, share| world.behind_walls = share);
        slider(key::WORLD_WALLS, key::WORLD_WALLS_HELP, &BEHIND_WALLS, now, percent(now, cx), set, cx)
    }

    fn game(&self, on: bool, inside: bool, cx: &App) -> Div {
        let mut rows = group(cx).child(setting_row(eyebrow(t(cx, key::WORLD_GAME), cx), div(), cx));
        if let Some(game) = self.board.read(cx).game() {
            let trainers = self.trainers.clone();
            let profile = trainers.read(cx).game_profile(game);
            if on {
                let (trainers, game) = (trainers.clone(), game.clone());
                let aim = profile.aim.unwrap_or(0);
                let raise = move |aim, cx: &mut App| trainers.update(cx, |trainers, cx| trainers.set_aim(&game, aim, cx));
                let shown = percent(aim, cx);
                rows = rows.child(slider(key::OVERLAY_WORLD_AIM, key::WORLD_AIM_HELP, &AIMS, aim, shown, raise, cx));
            }
            let game = game.clone();
            let behind = profile.behind.unwrap_or(0);
            let shown = if behind == 0 { t(cx, key::OVERLAY_WORLD_BEHIND_AUTO) } else { metres(behind, cx) };
            let hang = move |behind, cx: &mut App| trainers.update(cx, |trainers, cx| trainers.set_behind(&game, behind, cx));
            rows = rows.child(slider(key::OVERLAY_WORLD_BEHIND, key::WORLD_BEHIND_HELP, &BEHIND, behind, shown, hang, cx));
        }
        if on && inside {
            for cap in &self.caps {
                let action = cap.read(cx).global();
                rows = rows.child(row(caption(action), hint(action), cap.clone(), cx));
            }
        }
        rows
    }
}

impl Render for Pins {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = self.settings.read(cx).prefs().world;
        let game = self.board.read(cx).game();
        let Works { inside, bodies } = self.slots.as_ref().map_or_else(Works::default, |slots| (slots.works)(game, cx));
        let on = toggle(key::OVERLAY_WORLD.0, t(cx, key::OVERLAY_WORLD), now.on, self.change(|world, on| world.on = on), cx);
        let on = h_flex().flex_none().gap(tokens(cx).u(2.)).child(self.shows.clone()).child(on);
        let mut top = group(cx).border_t_0().child(row(key::OVERLAY_WORLD, key::WORLD_PINS_HELP, on, cx));
        if now.on {
            let shown = world::Settings { behind_walls: if inside { now.behind_walls } else { 100 }, ..now };
            // The looks first: a higher one moves nothing under the mouse.
            let smaller = |world: &mut world::Settings, on| world.dynamic = on;
            let groups = |world: &mut world::Settings, on| world.grouping = on;
            let menus = |world: &mut world::Settings, on| world.hide_in_menus = on;
            top = top
                .child(self.styles(now, window, cx))
                .when(bodies, |top| top.child(self.solids(now, window, cx)))
                .child(self.size(now, cx))
                .child(self.switch(key::WORLD_DYNAMIC, key::WORLD_DYNAMIC_HELP, now.dynamic, smaller, cx))
                .child(self.switch(key::WORLD_GROUPING, key::WORLD_GROUPING_HELP, now.grouping, groups, cx))
                .when(inside, |top| top.child(self.walls(now.behind_walls, cx)))
                .child(self.switch(key::WORLD_MENUS, key::WORLD_MENUS_HELP, now.hide_in_menus, menus, cx))
                .child(self.preview(shown, window, cx));
        }
        // The return button must stay available with pins off.
        top = top.children(self.slots.as_ref().map(|slots| slots.look.clone()));
        let mut body = v_flex().child(top);
        if now.on {
            body = body.child(self.density(now, cx)).child(self.keys(now, inside, cx));
        }
        if now.on || self.board.read(cx).game().is_some() {
            body = body.child(self.game(now.on, inside, cx));
        }
        bar(Edge::Left, cx)
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .occlude()
            .child(scroll_area("pins-scroll").flex_1().min_h_0().child(body))
            .children(self.slots.as_ref().map(|slots| slots.camera.clone()))
    }
}

fn percent(value: u8, cx: &App) -> SharedString {
    format!("{}%", digits(cx, &value.to_string())).into()
}

fn metres(value: impl Into<f64>, cx: &App) -> SharedString {
    tf(cx, key::OVERLAY_NEARBY_METRES, &[("n", Arg::Num(value.into()))])
}

/// Settings that go together, under a line.
fn group(cx: &App) -> Div {
    let tk = tokens(cx);
    v_flex().gap(tk.u(1.)).px(tk.u(INSET)).py(tk.u(3.)).border_t_1().border_color(tk.color.stroke_1)
}

fn section(title: Key, help: Key, choices: impl IntoElement, cx: &App) -> Div {
    group(cx).child(setting_row(info(eyebrow(t(cx, title), cx), help, cx), choices, cx))
}

fn row(title: Key, help: Key, control: impl IntoElement, cx: &App) -> Div {
    setting_row(explained(title, help, cx), control, cx)
}

fn slider<T: Copy + Into<u32> + 'static>(
    title: Key,
    help: Key,
    options: &'static [T],
    now: T,
    shown: SharedString,
    set: impl Fn(T, &mut App) + 'static,
    cx: &App,
) -> Div {
    let track = stops(title.0, t(cx, title), options, now, shown, set, cx);
    row(title, help, track, cx)
}
