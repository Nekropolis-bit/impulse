//! A tick of the pins: whether they may be drawn, what stands where, which of them is aimed at, and what of it goes to the game.

use std::time::Instant;

use client::{
    bindings::Global,
    map::{Place, world::Settings},
};
use gpui_kit::{App, Context};
use model::{Body, Places, Projection};

use super::{
    Pins, WorldPins,
    crowd::{self, Seen, Spot, arranged},
    focus::{self, Target},
    painter::{Beside, Painter, Shown, pose},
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
/// How far a body goes to each side, by its height.
const HALF: f32 = 0.27;

/// Where the pins of a tick stand.
struct Stood {
    /// Each with whether it is over a body.
    spots: Vec<(Spot, bool)>,
    /// The pin aimed at.
    focus: Option<usize>,
}

/// A body under a pin, in pixels.
struct Risen {
    /// Its head: a camera that leans has it aside of the place.
    top: [f32; 2],
    tall: f32,
    /// To each side.
    half: f32,
}

impl Risen {
    fn new(point: [f32; 3], [_, low]: [f32; 2], projection: &Projection) -> Option<Self> {
        let top = (projection.pixel)((projection.head)(point)?)?;
        let tall = (low - top[1]).max(0.);
        Some(Self { top, tall, half: tall * HALF })
    }
}

/// The flat pin, and the body too for the one whose it is. `head`: of the flat one, over its place.
fn targets(
    spot: &Spot,
    place: Option<[f32; 2]>,
    risen: Option<&Risen>,
    (head, scale): (f32, f32),
    held: bool,
) -> impl Iterator<Item = Target> + use<> {
    let [along, down] = spot.shift.map(|by| by * scale);
    let flat = risen.map(|risen| risen.top).or(place);
    let flat = flat.map(|[x, y]| Target { at: [x + along, y + down], head: head * scale, half: 0., held });
    let body = place.zip(risen).filter(|_| spot.place == spot.pin);
    flat.into_iter().chain(body.map(|(at, risen)| Target { at, head: risen.tall, half: risen.half, held }))
}

impl WorldPins {
    /// Shows the pins; what the one aimed at tells. `None`: nothing stands now, and an edit has nowhere to go on.
    pub(super) fn stand(&mut self, cx: &mut Context<Self>) -> Option<Option<Sight>> {
        let mut settings = self.settings.read(cx).prefs().world;
        let bodies = self.in_game.read(cx).scene()?.bodies();
        // One that is moved shows its very place.
        settings.solid = settings.solid.filter(|_| bodies && self.edit.is_none());
        if !self.ready(settings, cx)? {
            return Some(None);
        }
        let (pins, points) = self.placed(settings, cx)?;
        let body = settings.solid.map(|solid| Body { solid, metre: self.span(1., cx), share: settings.share() });
        let Stood { spots, focus } = self.parted(&pins, &points, (settings, body), cx)?;
        self.focus = focus.map(|i| (pins[i].place.clone(), pins[i].at));
        self.fan = spots.iter().find(|(spot, _)| spot.parted).map(|(spot, _)| pins[spot.pin].place.clone());
        let slack = self.span(SLACK, cx);
        let shown = spots.into_iter().map(|(spot, stands)| {
            let (pin, aimed) = (&pins[spot.pin], Some(spot.pin) == focus);
            // The tracked one is looked for, and nobody knows where one at the player's height is.
            let fades = settings.walls && !aimed && !pin.tracked() && !pin.level;
            Shown { pin, at: points[spot.place], aimed, slack: if fades { slack } else { 0. }, spot, stands }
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
        scene.show(marks, body);
        Some(sight)
    }

    /// Whether they are drawn in this tick. `None`: nothing stands now.
    fn ready(&mut self, settings: Settings, cx: &App) -> Option<bool> {
        let (Pins { painter, .. }, in_game) = (self.pins.as_mut()?, self.in_game.read(cx));
        let scene = in_game.scene()?;
        if self.in_menu || in_game.veiled() {
            // A shot hides the marks for a moment: an edit waits for them.
            self.focus = None;
            return Some(false);
        }
        let (size, map) = (scene.frame()?, self.live.read(cx).copy(cx)?);
        let language = cx.global::<Texts>().revision();
        if painter.as_ref().is_some_and(|painter| painter.serves(size, settings.share(), map, language)) {
            return Some(true);
        }
        scene.clear();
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
    fn parted(&self, pins: &[Standing], points: &[[f32; 3]], (settings, body): (Settings, Option<Body>), cx: &App) -> Option<Stood> {
        let scene = self.in_game.read(cx).scene()?;
        let (size, projection) = (scene.frame()?, scene.projection(body));
        let scale = self.pins.as_ref()?.painter.as_ref()?.scale;
        let within = |[x, y]: [f32; 2]| (0. ..size.0 as f32).contains(&x) && (0. ..size.1 as f32).contains(&y);
        let groups = |pin: &Standing| settings.grouping && !pin.tracked();
        let pixels: Vec<_> = points.iter().map(|&at| (projection.as_ref()?.pixel)(at)).collect();
        let stands = |i: usize| pose(&pins[i], Spot::alone(i), false).stands(&settings);
        let risen = |i: usize| Risen::new(points[i], pixels[i]?, projection.as_ref().filter(|_| stands(i))?);
        let risen: Vec<_> = (0..pins.len()).map(risen).collect();
        let seen: Vec<_> = (0..pins.len())
            .map(|i| {
                let (head, half) = risen[i].as_ref().map_or((0., 0.), |risen| (risen.tall, risen.half));
                let pixel = pixels[i].filter(|&[x, y]| within([x, y]) || within([x, y - head]));
                let kind = groups(&pins[i]).then_some(pins[i].marker.found);
                Seen { at: points[i], pixel, head, half, kind, sought: pins[i].tracked() }
            })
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
                let [_, head] = head(settings.style, Detail::Full);
                let targets = spots.iter().flat_map(|spot| {
                    let (place, risen) = (pixels[spot.place], risen[spot.place].as_ref());
                    targets(spot, place, risen, (head, scale), held == Some(spot.pin)).map(|target| (spot.pin, target))
                });
                focus::closest(targets, aim, size.1, projection.focal)
            }),
        };
        let spots = spots.into_iter().map(|spot| (spot, risen[spot.place].is_some())).collect();
        Some(Stood { spots, focus })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn over_a_body_each_flag_of_a_column_is_aimed_at_by_itself_and_the_body_is_the_first_ones() {
        let spot = |pin, up| Spot { shift: [0., up], place: 0, parted: true, ..Spot::alone(pin) };
        let risen = Risen { top: [520., 566.], tall: 100., half: 27. };
        let spots = [spot(0, 0.), spot(1, -46.)];
        let pick = |aim| {
            let all = spots
                .iter()
                .flat_map(|spot| targets(spot, Some([500., 666.]), Some(&risen), (24.5, 1.), false).map(|target| (spot.pin, target)));
            focus::closest(all, aim, 1080, 1000.)
        };
        assert_eq!([[520, 541], [520, 497], [500, 620], [500, 700]].map(pick), [Some(0), Some(1), Some(0), None]);
    }
}
