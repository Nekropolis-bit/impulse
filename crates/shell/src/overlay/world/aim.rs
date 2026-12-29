//! PIN THERE: its key shows where the player looks, until it comes again, and another puts a pin there. The overlay in the game keeps
//! the ring under the aim itself, and tells how far that is, by the depth of the game's own frames.

use std::time::Duration;

use client::bindings::Global;
use futures::future::{self, Either};
use gpui_kit::{App, Context};
use model::{Key, Places, Surface};

use super::{Painter, Pins, WorldPins};
use crate::{map::Ground, ui::key};

/// The overlay in the game looks for a frame with depth for a second or two itself; a game that draws nothing never answers.
const WITHIN: Duration = Duration::from_secs(3);
/// Metres. What is farther is scenery: a sky with stars has a depth too.
const FARTHEST: f32 = 2000.;

impl WorldPins {
    pub fn aim(&mut self, cx: &mut Context<Self>) {
        if self.aim.is_some() {
            self.end_aim(cx);
            return self.show(cx);
        }
        if self.layer.read(cx).is_over() {
            return;
        }
        if self.in_game.read(cx).world_over() {
            return self.notes.update(cx, |notes, cx| notes.world_nowhere(Some(key::OVERLAY_WORLD_INSIDE), cx));
        }
        if self.pins.is_none() || !self.eye.read(cx).sees() {
            return self.notes.update(cx, |notes, cx| notes.world_unfound(cx));
        }
        self.layer.update(cx, |layer, cx| layer.set_aiming(true, cx));
        self.notes.update(cx, |notes, cx| notes.aiming(cx));
        if let Some(draft) = &mut self.edit {
            draft.disarm();
        }
        // Only to hear whether this game's depth is ever told.
        self.ask(false, cx);
        self.show(cx);
    }

    pub fn put_there(&mut self, cx: &mut Context<Self>) {
        if self.aim.is_some() {
            self.ask(true, cx);
        }
    }

    pub(super) fn end_aim(&mut self, cx: &mut Context<Self>) {
        if self.aim.take().is_none() {
            return;
        }
        self.layer.update(cx, |layer, cx| layer.set_aiming(false, cx));
        self.notes.update(cx, |notes, cx| notes.aimed(cx));
        if let Some(scene) = self.in_game.read(cx).scene() {
            scene.aim(None);
        }
    }

    /// Where a pin would go, while it is asked. Its sprites came with the marks' atlas.
    pub(super) fn draw_aim(&self, cx: &App) {
        let in_game = self.in_game.read(cx);
        let Some(scene) = in_game.scene().filter(|_| !in_game.veiled()) else { return };
        let aimed = self.aim.as_ref().and_then(|_| self.aimed(cx)).zip(self.painted());
        let button = self.layer.read(cx).key(Global::PinPut).and_then(Key::button).unwrap_or(0);
        scene.aim(aimed.and_then(|(at, painter)| painter.aim(at, self.counted(cx), self.reach(cx), button)));
    }

    /// Once its atlas is in the game.
    fn painted(&self) -> Option<&Painter> {
        self.pins.as_ref()?.painter.as_ref().filter(|painter| painter.atlas.given())
    }

    /// The ring's number is told as the pins' labels tell theirs: from the player, along the ground.
    fn counted(&self, cx: &App) -> Option<[[f32; 3]; 2]> {
        let Pins { frame: Some(frame), tracker, .. } = self.pins.as_ref()? else { return None };
        let (here, ground) = (tracker.read(cx).on(frame)?.position, frame.ground());
        Some(match self.live.read(cx).copy(cx)?.places {
            Places::Camera => [here, ground].map(|of| of.map(|along| along as f32)),
            Places::Trainer => {
                let fit = self.eye.read(cx).fit()?;
                [fit.to_camera(here), fit.counts(ground)]
            }
        })
    }

    /// Of the game's frame: its middle, or above it as this game wants.
    pub(super) fn aimed(&self, cx: &App) -> Option<[u32; 2]> {
        let (width, height) = self.in_game.read(cx).scene()?.frame()?;
        let above = u32::from(self.trainers.read(cx).game_profile(self.runs.read(cx).live_game()?).aim.unwrap_or(0));
        Some([width / 2, (height / 2).saturating_sub(height * above / 100)])
    }

    /// From the camera, in its units.
    fn reach(&self, cx: &App) -> f32 {
        self.counted(cx).map_or(f32::INFINITY, |[_, scale]| FARTHEST / scale.into_iter().fold(0., f32::max))
    }

    fn reaches(&self, at: [f32; 3], cx: &App) -> bool {
        let camera = self.in_game.read(cx).scene().and_then(|scene| scene.camera());
        camera.is_none_or(|camera| (0..3).map(|i| (at[i] - camera.at[i]).powi(2)).sum::<f32>().sqrt() <= self.reach(cx))
    }

    fn ask(&mut self, puts: bool, cx: &mut Context<Self>) {
        let scene = self.in_game.read(cx).scene();
        let Some(told) = scene.zip(self.aimed(cx)).map(|(scene, at)| scene.pick(at)) else { return self.end_aim(cx) };
        let onto = self.live.read(cx).ground(cx);
        self.aim = Some(cx.spawn(async move |pins, cx| {
            let surface = match future::select(told, cx.background_executor().timer(WITHIN)).await {
                Either::Left((surface, _)) => surface,
                Either::Right(_) => Surface::Nothing,
            };
            pins.update(cx, |pins, cx| pins.told(surface, puts, onto, cx)).ok();
        }));
    }

    fn told(&mut self, surface: Surface, puts: bool, onto: Option<Ground>, cx: &mut Context<Self>) {
        let never = surface == Surface::Unsupported;
        let put = matches!(surface, Surface::Point(at) if puts && self.reaches(at, cx) && onto.is_some_and(|onto| self.put(at, &onto, cx)));
        if put || never {
            self.end_aim(cx);
            self.show(cx);
        }
        if never || puts && !put {
            self.notes.update(cx, |notes, cx| notes.world_nowhere(never.then_some(key::OVERLAY_WORLD_NO_DEPTH), cx));
        }
    }

    /// `onto`: the live map as the place was asked for. Another by now lies otherwise.
    fn put(&mut self, at: [f32; 3], onto: &Ground, cx: &mut Context<Self>) -> bool {
        if self.live.read(cx).ground(cx).as_ref() != Some(onto) {
            return false;
        }
        let fit = self.eye.read(cx).fit();
        let place = match onto.places {
            Places::Camera => Some(at.map(f64::from)),
            Places::Trainer => fit.map(|fit| fit.to_game(at)),
        };
        let Some(at) = place else { return false };
        let Some(draft) = &mut self.edit else { return self.maps.update(cx, |maps, cx| maps.pin_at(onto, at, cx)) };
        let painter = self.pins.as_ref().and_then(|pins| pins.painter.as_ref());
        if !self.live.read(cx).copy(cx).zip(painter).is_some_and(|(map, painter)| painter.holds(map)) {
            return false;
        }
        draft.move_to(at);
        true
    }
}
