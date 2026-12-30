//! A tick of the pins: whether they may be drawn, what stands where, which of them is aimed at, and what of it goes to the game.

use std::time::Instant;

use client::{
    bindings::Global,
    map::{Place, world::Settings},
};
use gpui_kit::{App, Context};
use model::Places;

use super::{
    Pins, WorldPins,
    crowd::{self, Seen, Spot, arranged},
    focus,
    painter::{Beside, Painter, Shown},
    road,
    sight::{self, Sight},
};
use crate::{
    hotkeys::key_text,
    map::{Detail, LabelAt, Standing, head},
    ui::text::Texts,
};

/// Metres that something may stand before a pin and not hide it: maps place pins by hand.
const SLACK: f32 = 1.;

impl WorldPins {
    /// Shows the pins; what the one aimed at tells. `None`: nothing stands now, and an edit has nowhere to go on.
    pub(super) fn stand(&mut self, cx: &mut Context<Self>) -> Option<Option<Sight>> {
        let settings = self.settings.read(cx).prefs().world;
        if !self.ready(settings, cx)? {
            return Some(None);
        }
        let (pins, points) = self.placed(settings, cx)?;
        let (spots, focus) = self.parted(&pins, &points, settings, cx)?;
        self.focus = focus.map(|i| (pins[i].place.clone(), pins[i].at));
        self.fan = spots.iter().find(|spot| spot.parted).map(|spot| pins[spot.pin].place.clone());
        let slack = self.span(SLACK, cx);
        let shown = spots.iter().map(|&spot| {
            let (pin, aimed) = (&pins[spot.pin], Some(spot.pin) == focus);
            // The tracked one is looked for, and nobody knows where one at the player's height is.
            let fades = settings.walls && !aimed && !pin.tracked() && !pin.level;
            Shown { pin, at: points[spot.place], aimed, slack: if fades { slack } else { 0. }, spot }
        });
        let shown: Vec<_> = shown.collect();
        let sight = focus.and_then(|i| self.sighted(&pins[i], settings, cx));
        let beside = sight.as_ref().and_then(|sight| self.beside(sight, settings, cx));
        let scene = self.in_game.read(cx).scene()?;
        let painter = self.pins.as_mut()?.painter.as_mut()?;
        let marks = painter.marks(&shown, self.live.read(cx), settings, beside, cx);
        if let Some(bgra) = painter.atlas.fresh() {
            scene.atlas(painter.atlas.size, bgra);
        }
        scene.show(marks);
        Some(sight)
    }

    /// Whether they are drawn in this tick. `None`: nothing stands now.
    fn ready(&mut self, settings: Settings, cx: &App) -> Option<bool> {
        let (Pins { painter, .. }, in_game) = (self.pins.as_mut()?, self.in_game.read(cx));
        let scene = in_game.scene()?;
        if in_game.veiled() {
            // A shot hides the marks for a moment: an edit waits for them.
            self.focus = None;
            return Some(false);
        }
        let (size, map) = (scene.frame()?, self.live.read(cx).copy(cx)?);
        let language = cx.global::<Texts>().revision();
        if painter.as_ref().is_some_and(|painter| painter.serves(size, settings.share(), map, language)) {
            return Some(true);
        }
        scene.show(Vec::new());
        scene.aim(None);
        // An edit is of the map it began on, however its marks are drawn.
        let kept = painter.as_ref().is_some_and(|painter| painter.holds(map));
        *painter = Some(Painter::new(size, settings.share(), map, cx));
        self.focus = None;
        kept.then_some(false)
    }

    /// Those around the player, or the one that is moved, each with its place in the camera's world.
    fn placed(&self, settings: Settings, cx: &App) -> Option<(Vec<Standing>, Vec<[f32; 3]>)> {
        let Pins { frame, tracker, .. } = self.pins.as_ref()?;
        let (live, layer) = (self.live.read(cx), self.layer.read(cx));
        let places = live.copy(cx)?.places;
        let fit = self.eye.read(cx).fit().filter(|_| places == Places::Trainer);
        if places == Places::Trainer && fit.is_none() || layer.is_over() && !layer.peeking() {
            return None;
        }
        let player = tracker.read(cx).on(frame.as_ref()?)?;
        let draft = self.edit.as_ref().map(|draft| (&draft.place, draft.at));
        let pins = live.standing(player, settings, draft, cx);
        if draft.is_some() && pins.is_empty() {
            // Gone from the map, it cannot be moved.
            return None;
        }
        let points = pins.iter().map(|pin| fit.map_or_else(|| pin.at.map(|along| along as f32), |fit| fit.to_camera(pin.at))).collect();
        Some((pins, points))
    }

    /// Where the camera has them stand, and the one aimed at.
    fn parted(&self, pins: &[Standing], points: &[[f32; 3]], settings: Settings, cx: &App) -> Option<(Vec<Spot>, Option<usize>)> {
        let scene = self.in_game.read(cx).scene()?;
        let (size, projection) = (scene.frame()?, scene.projection());
        let scale = self.pins.as_ref()?.painter.as_ref()?.scale;
        let pixel = |i: usize| (projection.as_ref()?.pixel)(points[i]);
        let within = |[x, y]: &[f32; 2]| (0. ..size.0 as f32).contains(x) && (0. ..size.1 as f32).contains(y);
        let groups = |pin: &Standing| settings.grouping && !pin.tracked();
        let seen: Vec<_> = (0..pins.len())
            .map(|i| Seen { at: points[i], pixel: pixel(i).filter(within), kind: groups(&pins[i]).then_some(pins[i].marker.found) })
            .collect();
        let index = |place: &Place| pins.iter().position(|pin| pin.place == *place);
        let turned = self.held_by_wheel();
        let aiming = self.edit.is_none() && self.layer.read(cx).in_front() && self.aim.is_none() && self.eye.read(cx).sees();
        let aim = self.aimed(cx).filter(|_| aiming || turned.is_some());
        let crosshair = aim.map(|at| crowd::Aim {
            at: at.map(|at| at as f32),
            scale,
            column: LabelAt::of(settings.style) == LabelAt::Beside,
            held: turned.or(self.fan.as_ref()).and_then(index),
            stays: turned.is_some(),
        });
        let angle = projection.as_ref().map_or(0., |projection| crowd::CLOSE * scale / projection.focal);
        let spots = arranged(&seen, scene.camera().map(|camera| camera.at), angle, crosshair);
        let focus = match (&self.edit, turned) {
            (Some(_), _) => Some(0),
            (None, Some(turned)) => index(turned),
            (None, None) => aim.zip(projection.as_ref()).and_then(|(aim, projection)| {
                let held = self.focus.as_ref().and_then(|(place, _)| index(place));
                let at = |spot: &Spot| {
                    let ([x, y], [along, down]) = (pixel(spot.place)?, spot.shift.map(|by| by * scale));
                    Some((spot.pin, [x + along, y + down], held == Some(spot.pin)))
                };
                let [_, head] = head(settings.style, Detail::Full);
                focus::closest(spots.iter().filter_map(at), aim, size.1, projection.focal, head * scale)
            }),
        };
        Some((spots, focus))
    }

    fn sighted(&mut self, pin: &Standing, settings: Settings, cx: &App) -> Option<Sight> {
        let (layer, draft) = (self.layer.read(cx), self.edit.as_ref());
        let can = match draft {
            Some(draft) => sight::moving(draft.confirming(Instant::now()), !self.in_game.read(cx).world_over(), layer.pinning.aiming),
            None => sight::offered(pin, self.maps.read(cx).can_mark_live(cx), settings),
        };
        let keys = sight::Keys::new(can.iter().copied(), layer, self.held);
        let Pins { frame, painter, .. } = self.pins.as_mut()?;
        let moved = draft.zip(frame.as_ref()).map(|(draft, frame)| draft.moved(frame));
        Some(Sight::new(pin, moved, (can, keys), self.live.read(cx), painter.as_mut()?, cx))
    }

    fn beside(&self, sight: &Sight, settings: Settings, cx: &App) -> Option<Beside> {
        let layer = self.layer.read(cx);
        let text = |global| layer.key(global).map(|key| key_text(Some(key)));
        match sight.moved {
            Some(_) => (!layer.pinning.aiming).then(|| Beside::Road(road::keys(text))),
            None if self.wheel.is_some() => None,
            None if self.wheels(cx) => text(Global::PinWheel).filter(|_| !sight.can.is_empty()).map(Beside::Hold),
            None => sight.keys.hold().filter(|_| settings.hold).map(Beside::Hold),
        }
    }
}
