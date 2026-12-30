//! The live map's pins in the game's own world: the overlay in the game draws each on its place, in the game's own frame, by
//! the camera the `Eye` found. Here is what to show: which pins and how they look.

mod aim;
mod atlas;
mod crowd;
mod cues;
mod edit;
mod eye;
mod focus;
mod painter;
mod road;
mod sight;
mod stand;
mod wheel;

use std::{mem, time::Duration};

use client::camera::{Menu, Seen};
use foreground::Cursor;
use futures::StreamExt;
use gpui_kit::{App, Context, Entity, Task};
use model::{CanvasEvent, Frame, Modifiers, Projection};

use super::{
    Layer,
    cards::notes::Notes,
    in_game::{InGame, InGameEvent, WHEEL_LAYER},
};
use crate::{
    map::{LiveMap, Maps},
    run::{GameEvent, Lease, Runs, Tracker},
    settings::Settings,
    trainer::Trainers,
};
pub(super) use eye::Eye;
use eye::EyeEvent;
use painter::Painter;
pub(super) use sight::Sight;
use wheel::Wheel;

const WM_MOUSEMOVE: u32 = 0x200;

/// The camera is the overlay's to follow, in each frame: this is for the player's place and what the labels say.
const EVERY: Duration = Menu::INTERVAL.saturating_mul(TIMES);
const TIMES: u32 = 5;

pub(super) struct WorldPins {
    in_game: Entity<InGame>,
    layer: Entity<Layer>,
    maps: Entity<Maps>,
    live: Entity<LiveMap>,
    runs: Entity<Runs>,
    trainers: Entity<Trainers>,
    settings: Entity<Settings>,
    eye: Entity<Eye>,
    notes: Entity<Notes>,
    pins: Option<Pins>,
    focus: Option<(client::map::Place, [f64; 3])>,
    // One of those that part at the crosshair.
    fan: Option<client::map::Place>,
    edit: Option<edit::Draft>,
    // What the bar of keys tells, and the modifiers held for it.
    sight: Option<Sight>,
    held: Modifiers,
    wheel: Option<Wheel>,
    // PIN THERE is on, with what it asked last.
    aim: Option<Task<()>>,
    // This canvas draws no marks.
    markless: bool,
    // The live game's, learned while pins stand.
    menu: Menu,
    in_menu: bool,
}

/// The map's, while they are wanted.
struct Pins {
    // `None`: the user's own map, which begins where the camera is found.
    frame: Option<Frame>,
    tracker: Entity<Tracker>,
    painter: Option<Painter>,
    // The player's place and the camera.
    _leases: [Lease; 2],
    _ticks: Task<()>,
}

impl WorldPins {
    pub fn new(
        layer: &Entity<Layer>,
        maps: &Entity<Maps>,
        (runs, trainers): (&Entity<Runs>, &Entity<Trainers>),
        settings: &Entity<Settings>,
        eye: &Entity<Eye>,
        notes: &Entity<Notes>,
        cx: &mut Context<Self>,
    ) -> Self {
        let in_game = layer.read(cx).in_game.clone();
        let live = maps.read(cx).live_map().clone();
        cx.subscribe(&in_game, |pins, _, event: &InGameEvent, cx| {
            match event {
                InGameEvent::Canvas(CanvasEvent::Input { layer: WHEEL_LAYER, message: WM_MOUSEMOVE, lparam, .. }) => {
                    return pins.turn_wheel([*lparam as i16, (*lparam >> 16) as i16].map(i32::from), cx);
                }
                InGameEvent::Canvas(CanvasEvent::Input { .. }) => return,
                InGameEvent::Gone => pins.markless = false,
                _ => {}
            }
            pins.settle(cx);
        })
        .detach();
        cx.subscribe(eye, |pins, _, event: &EyeEvent, cx| match event {
            EyeEvent::Opened => {
                pins.cancel_edit(cx);
                if let Some(pins) = &mut pins.pins {
                    pins.painter = None;
                }
            }
            EyeEvent::Markless => {
                pins.markless = true;
                pins.settle(cx);
            }
        })
        .detach();
        cx.subscribe(runs, |pins, _, _: &GameEvent, cx| pins.settle(cx)).detach();
        cx.observe(&live, |pins, _, cx| pins.settle(cx)).detach();
        cx.observe(settings, |pins, _, cx| pins.settle(cx)).detach();
        cx.subscribe(layer, |pins, _, playing: &super::Playing, cx| {
            if !matches!(playing, super::Playing::Front(_)) {
                pins.close_wheel(false, cx);
                pins.cancel_edit(cx);
                pins.end_aim(cx);
            }
        })
        .detach();
        cx.subscribe(layer, |pins, _, &super::LetGo { acts }, cx| pins.close_wheel(acts, cx)).detach();
        let input = layer.read(cx).input.clone();
        if let Some(mut held) = input.update(cx, |input, _| input.held_modifiers()) {
            cx.spawn(async move |pins, cx| {
                while let Some(held) = held.next().await {
                    let told = pins.update(cx, |pins, cx| {
                        pins.held = held;
                        if pins.focus.is_some() {
                            pins.show(cx);
                        }
                    });
                    if told.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
        // The HUD hides the pins at once.
        cx.observe(layer, |pins, layer, cx| {
            if layer.read(cx).is_over() {
                pins.end_aim(cx);
            }
            pins.show(cx);
        })
        .detach();
        Self {
            in_game,
            layer: layer.clone(),
            maps: maps.clone(),
            live,
            runs: runs.clone(),
            trainers: trainers.clone(),
            settings: settings.clone(),
            eye: eye.clone(),
            notes: notes.clone(),
            pins: None,
            focus: None,
            fan: None,
            edit: None,
            sight: None,
            held: Modifiers::default(),
            wheel: None,
            aim: None,
            markless: false,
            menu: Menu::default(),
            in_menu: false,
        }
    }

    /// Takes up the live map's pins, or lets go of them.
    fn settle(&mut self, cx: &mut Context<Self>) {
        if self.runs.read(cx).live_game().is_none() {
            self.menu = Menu::default();
        }
        let on = self.settings.read(cx).prefs().world.on && !self.markless && self.in_game.read(cx).opens_world(cx);
        self.maps.update(cx, |maps, cx| maps.set_standing(on, cx));
        let wanted = self.live.read(cx).placing(cx).filter(|_| on);
        if self.pins.as_ref().map(|pins| (pins.frame.as_ref(), &pins.tracker)) == wanted {
            return;
        }
        let wanted = wanted.map(|(frame, tracker)| (frame.cloned(), tracker.clone()));
        if let Some(scene) = self.in_game.read(cx).scene() {
            scene.clear();
        }
        self.cancel_edit(cx);
        self.in_menu = self.menu.add(None);
        self.pins = wanted.and_then(|(frame, tracker)| self.open(frame, tracker, cx));
        if self.pins.is_none() {
            self.end_aim(cx);
            self.show(cx);
        }
        self.sight = None;
        cx.notify();
    }

    fn open(&self, frame: Option<Frame>, tracker: Entity<Tracker>, cx: &mut Context<Self>) -> Option<Pins> {
        let eye = self.runs.read(cx).live_run()?.1.eye;
        let leases = [
            tracker.update(cx, |tracker, cx| tracker.lease(EVERY, frame.as_ref(), true, cx)),
            eye.update(cx, |eye, cx| eye.lease(EVERY, None, true, cx)),
        ];
        let ticks = cx.spawn(async move |pins, cx| {
            for time in 0.. {
                let shown = pins.update(cx, |pins, cx| {
                    if pins.watch(cx) || time % TIMES == 0 {
                        pins.show(cx);
                    }
                });
                if shown.is_err() {
                    break;
                }
                cx.background_executor().timer(Menu::INTERVAL).await;
            }
        });
        Some(Pins { frame, tracker, painter: None, _leases: leases, _ticks: ticks })
    }

    /// Whether a menu of the game came or went.
    fn watch(&mut self, cx: &App) -> bool {
        let seen = self.seen(cx);
        let in_menu = self.menu.add(seen);
        if mem::replace(&mut self.in_menu, in_menu) == in_menu {
            return false;
        }
        log::debug!("pins in the game: in a menu: {in_menu}, its cursor shows: {:?}", seen.map(|seen| seen.shown));
        if let Some(scene) = self.in_game.read(cx).scene().filter(|_| in_menu) {
            scene.clear();
        }
        true
    }

    /// While the mouse is the game's, and nobody is at work on a pin.
    fn seen(&self, cx: &App) -> Option<Seen> {
        let (layer, idle) = (self.layer.read(cx), self.wheel.is_none() && self.edit.is_none() && self.aim.is_none());
        let watched = self.settings.read(cx).prefs().world.hide_in_menus && idle && layer.in_front() && !layer.is_over();
        let Projection { camera, focal, .. } = self.in_game.read(cx).scene().filter(|_| watched)?.projection(None)?;
        let Cursor { x, shown } = foreground::cursor()?;
        Some(Seen { camera, focal, cursor: x, shown })
    }

    fn show(&mut self, cx: &mut Context<Self>) {
        if !self.eye.read(cx).sees() || self.layer.read(cx).is_over() {
            self.end_aim(cx);
            self.cancel_edit(cx);
        }
        let stood = self.stand(cx);
        if stood.is_none() {
            if let Some(scene) = self.in_game.read(cx).scene() {
                scene.clear();
            }
            self.cancel_edit(cx);
        }
        let sight = stood.flatten();
        if self.sight != sight {
            let parts = |sight| Option::map(sight, |sight: &Sight| &sight.can);
            if let Some(open) = &mut self.wheel
                && parts(self.sight.as_ref()) != parts(sight.as_ref())
            {
                // They moved under the mouse: it has to point anew.
                open.pick = None;
            }
            self.sight = sight;
            cx.notify();
        }
        let sight = self.sight.as_ref().filter(|sight| !sight.can.is_empty() && self.edit.is_none() && self.eye.read(cx).sees());
        let wheel = sight.is_some() && self.wheels(cx);
        if !wheel && self.wheel.is_some() {
            // Closed, it shows anew: a neighbour may take the key at once.
            return self.close_wheel(false, cx);
        }
        self.layer.update(cx, |layer, cx| layer.set_wheel(wheel, cx));
        self.draw_aim(cx);
    }
}
