//! The live map's pins in the game's own world: the overlay in the game draws each on its place, in the game's own frame, by
//! the camera the `Eye` found. Here is what to show: which pins and how they look.

mod aim;
mod atlas;
mod edit;
mod eye;
mod focus;
mod hints;
mod label;
mod painter;

use std::time::Duration;

use gpui_kit::{Context, Entity, Task};
use model::{CanvasEvent, Frame, Places};

use super::{
    Layer,
    cards::notes::Notes,
    in_game::{InGame, InGameEvent},
};
use crate::{
    map::{LiveMap, Maps},
    run::{GameEvent, Lease, Runs, Tracker},
    settings::Settings,
    trainer::Trainers,
    ui::text::Texts,
};
pub(super) use eye::Eye;
use eye::EyeEvent;
use painter::Painter;

/// The camera is the overlay's to follow, in each frame: this is for the player's place and what the labels say.
const EVERY: Duration = Duration::from_millis(250);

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
    edit: Option<edit::Draft>,
    // PIN THERE is on, with what it asked last.
    aim: Option<Task<()>>,
    // This canvas draws no marks.
    markless: bool,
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
                pins.cancel_edit(cx);
                pins.end_aim(cx);
            }
        })
        .detach();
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
            edit: None,
            aim: None,
            markless: false,
        }
    }

    /// Takes up the live map's pins, or lets go of them.
    fn settle(&mut self, cx: &mut Context<Self>) {
        let on = self.settings.read(cx).prefs().world.on && !self.markless && self.in_game.read(cx).opens_world(cx);
        self.maps.update(cx, |maps, cx| maps.set_standing(on, cx));
        let wanted = self.live.read(cx).placing(cx).filter(|_| on);
        if self.pins.as_ref().map(|pins| (pins.frame.as_ref(), &pins.tracker)) == wanted {
            return;
        }
        let wanted = wanted.map(|(frame, tracker)| (frame.cloned(), tracker.clone()));
        if let Some(scene) = self.in_game.read(cx).scene() {
            scene.show(Vec::new());
        }
        self.cancel_edit(cx);
        self.pins = wanted.and_then(|(frame, tracker)| self.open(frame, tracker, cx));
        if self.pins.is_none() {
            self.end_aim(cx);
        }
    }

    fn open(&self, frame: Option<Frame>, tracker: Entity<Tracker>, cx: &mut Context<Self>) -> Option<Pins> {
        let eye = self.runs.read(cx).live_run()?.1.eye;
        let leases = [
            tracker.update(cx, |tracker, cx| tracker.lease(EVERY, frame.as_ref(), true, cx)),
            eye.update(cx, |eye, cx| eye.lease(EVERY, None, true, cx)),
        ];
        let ticks = cx.spawn(async move |pins, cx| {
            while pins.update(cx, |pins, cx| pins.show(cx)).is_ok() {
                cx.background_executor().timer(EVERY).await;
            }
        });
        Some(Pins { frame, tracker, painter: None, _leases: leases, _ticks: ticks })
    }

    fn show(&mut self, cx: &mut Context<Self>) {
        if !self.eye.read(cx).sees() || self.layer.read(cx).is_over() {
            self.end_aim(cx);
            self.cancel_edit(cx);
        }
        let aimed = self.aimed(cx);
        let (Some(Pins { frame, tracker, painter, .. }), in_game) = (&mut self.pins, self.in_game.read(cx)) else { return };
        let Some(scene) = in_game.scene() else { return self.cancel_edit(cx) };
        if in_game.veiled() {
            // A shot hides the marks for a moment: an edit waits for them.
            self.focus = None;
            return;
        }
        let Some(size) = scene.frame() else { return self.cancel_edit(cx) };
        let live = self.live.read(cx);
        let Some(map) = live.copy(cx) else {
            scene.show(Vec::new());
            return self.cancel_edit(cx);
        };
        let painter = match painter {
            Some(painter) if painter.serves(size, map, cx.global::<Texts>().revision()) => painter,
            _ => {
                scene.show(Vec::new());
                scene.aim(None);
                // An edit is of the map it began on, however its marks are drawn.
                let kept = painter.as_ref().is_some_and(|painter| painter.holds(map));
                *painter = Some(Painter::new(size, map, cx));
                self.focus = None;
                if !kept {
                    self.cancel_edit(cx);
                }
                return;
            }
        };
        let fit = self.eye.read(cx).fit().filter(|_| map.places == Places::Trainer);
        let layer = self.layer.read(cx);
        let player = frame.as_ref().and_then(|frame| tracker.read(cx).on(frame));
        let Some(player) = player.filter(|_| (map.places == Places::Camera || fit.is_some()) && !layer.is_over()) else {
            scene.show(Vec::new());
            return self.cancel_edit(cx);
        };
        let settings = self.settings.read(cx).prefs().world;
        let draft = self.edit.as_ref().map(|draft| (&draft.place, draft.at));
        let pins = live.standing(player, settings, &mut painter.images, painter.scale, draft, cx);
        let focus = if draft.is_some() {
            if pins.is_empty() {
                scene.show(Vec::new());
                return self.cancel_edit(cx);
            }
            Some(0)
        } else if layer.in_front() && self.aim.is_none() && self.eye.read(cx).sees() && !pins.is_empty() {
            let held = self.focus.as_ref().map(|(place, _)| place);
            aimed.and_then(|aim| focus::pick(&pins, fit.as_ref(), scene.projection()?, aim, size.1, held))
        } else {
            None
        };
        self.focus = focus.map(|i| (pins[i].place.clone(), pins[i].at));
        let hints = hints::Hints {
            layer,
            settings,
            writable: focus.is_some() && self.maps.read(cx).can_mark_live(cx),
            editing: draft.is_some(),
            confirming: self.edit.as_ref().is_some_and(|draft| draft.confirming(std::time::Instant::now())),
            ring: !in_game.world_over(),
        };
        let marks = painter.marks(&pins, fit.as_ref(), focus, hints, cx);
        if let Some(bgra) = painter.atlas.fresh() {
            scene.atlas(painter.atlas.size, bgra);
        }
        scene.show(marks);
        self.draw_aim(cx);
    }
}
