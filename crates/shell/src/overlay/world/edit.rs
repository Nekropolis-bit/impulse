//! A preview in map coordinates. Only a finished edit reaches the board.

use std::time::{Duration, Instant};

use client::{bindings::Global, camera::Fit, map::Place};
use gpui_kit::Context;
use model::{Camera, Frame, Places};

use super::WorldPins;
use crate::ui::key;

const CONFIRM: Duration = Duration::from_secs(3);

pub(super) struct Draft {
    pub place: Place,
    pub at: [f64; 3],
    from: [f64; 3],
    until: Option<Instant>,
}

#[derive(Debug, PartialEq)]
enum Change {
    Preview,
    Cancel,
    Save,
    Delete,
}

impl Draft {
    pub fn new(place: Place, at: [f64; 3]) -> Self {
        Self { place, at, from: at, until: None }
    }

    /// How far it went: along the ground and up, in metres.
    pub fn moved(&self, frame: &Frame) -> [f64; 2] {
        let up = frame.axes[2];
        let way = [0, 1, 2].map(|i| (self.at[i] - self.from[i]) / frame.metre);
        let along = (0..3).filter(|&i| i != up).map(|i| way[i].powi(2)).sum::<f64>().sqrt();
        [along, way[up]]
    }

    pub fn disarm(&mut self) {
        self.until = None;
    }

    pub fn move_to(&mut self, at: [f64; 3]) {
        self.disarm();
        self.at = at;
    }

    pub fn confirming(&self, now: Instant) -> bool {
        self.until.is_some_and(|until| now < until)
    }

    fn press(&mut self, action: Global, now: Instant, step: [f64; 3]) -> Change {
        match action {
            Global::PinSave => return Change::Save,
            Global::PinCancel => return Change::Cancel,
            Global::PinDelete if self.confirming(now) => return Change::Delete,
            Global::PinDelete => self.until = Some(now + CONFIRM),
            _ => self.move_to([0, 1, 2].map(|i| self.at[i] + step[i])),
        }
        Change::Preview
    }
}

fn nudge(action: Global, fast: bool, camera: Camera, frame: &Frame, fit: Option<Fit>) -> [f64; 3] {
    let (axis, sign) = match action {
        Global::PinLeft => (camera.right, -1.),
        Global::PinRight => (camera.right, 1.),
        Global::PinNear => (camera.forward, -1.),
        Global::PinFar => (camera.forward, 1.),
        Global::PinDown => ([0.; 3], -1.),
        Global::PinUp => ([0.; 3], 1.),
        _ => return [0.; 3],
    };
    let step = sign * frame.metre * if fast { 1. } else { 0.1 };
    let mut way = fit.map_or_else(|| axis.map(f64::from), |fit| fit.way(axis));
    let up = frame.axes[2];
    if matches!(action, Global::PinUp | Global::PinDown) {
        way[up] = step;
        return way;
    }
    way[up] = 0.;
    let length = way.iter().map(|v| v * v).sum::<f64>().sqrt();
    if length < 0.001 {
        return [0.; 3];
    }
    way.map(|v| v * step / length)
}

impl WorldPins {
    /// The draft goes unsaved, and no pin is under the crosshair.
    pub(super) fn cancel_edit(&mut self, cx: &mut Context<Self>) {
        self.focus = None;
        if self.edit.take().is_some() {
            self.end_aim(cx);
            self.layer.update(cx, |layer, cx| layer.set_editing(false, cx));
        }
    }

    pub fn press(&mut self, action: Global, cx: &mut Context<Self>) {
        if !self.layer.read(cx).in_front() || self.aim.is_some() && action != Global::PinCancel {
            return;
        }
        if self.edit.is_some() {
            if Global::EDIT.contains(&action) {
                self.adjust(action, cx);
                self.show(cx);
            }
            return;
        }
        let Some((place, _)) = self.focus.clone() else { return };
        // Never redirect a key to a neighbour between the last tick and the press.
        self.show(cx);
        let Some((current, at)) = &self.focus else { return };
        if current != &place {
            return;
        }
        match action {
            Global::PinFound => self.maps.update(cx, |maps, cx| maps.found_live(&place, cx)),
            Global::PinTrack => self.maps.update(cx, |maps, cx| maps.track_live(&place, cx)),
            Global::PinTravel => self.maps.update(cx, |maps, cx| maps.travel_live(&place, cx)),
            Global::PinEdit if self.maps.update(cx, |maps, cx| maps.edit_live(&place, cx)) => {
                self.edit = Some(Draft::new(place, *at));
                self.layer.update(cx, |layer, cx| layer.set_editing(true, cx));
            }
            _ => return,
        }
        self.show(cx);
    }

    fn adjust(&mut self, action: Global, cx: &mut Context<Self>) {
        let Some(draft) = &mut self.edit else { return };
        let map = self.live.read(cx).copy(cx);
        let painter = self.pins.as_ref().and_then(|p| p.painter.as_ref());
        let Some(map) = map.filter(|map| painter.is_some_and(|p| p.holds(map))) else { return self.cancel_edit(cx) };
        let Some(camera) = self.in_game.read(cx).scene().and_then(|scene| scene.camera()) else { return self.cancel_edit(cx) };
        let Some(frame) = &map.frame else { return self.cancel_edit(cx) };
        let fit = self.eye.read(cx).fit().filter(|_| map.places == Places::Trainer);
        if map.places == Places::Trainer && fit.is_none() {
            return self.cancel_edit(cx);
        }
        let step = nudge(action, self.layer.read(cx).fast > 0, camera, frame, fit);
        let change = draft.press(action, Instant::now(), step);
        match change {
            Change::Preview => return,
            Change::Cancel => (),
            Change::Delete | Change::Save => {
                let at = (change == Change::Save).then_some(draft.at);
                if !self.maps.update(cx, |maps, cx| maps.finish_live(&draft.place, at, cx)) {
                    self.notes.update(cx, |notes, cx| notes.pin_notice(key::WORLD_RETRY, cx));
                    return;
                }
                let message = if at.is_some() { key::OVERLAY_PIN_SAVED } else { key::WORLD_DELETED };
                self.notes.update(cx, |notes, cx| notes.pin_notice(message, cx));
            }
        }
        self.cancel_edit(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use model::Point;

    #[test]
    fn movement_is_flat_screen_relative_and_in_metres() {
        let camera = Camera { at: [0.; 3], right: [-1., 0., 0.], forward: [0., 0.8, -0.6], up: 1, near: 0.1 };
        let frame = Frame::straight([2, 0, 1], Point { x: 0., y: 0. }, (0.001, 0.001));
        assert_eq!(nudge(Global::PinLeft, false, camera, &frame, None), [0.1, 0., 0.]);
        assert_eq!(nudge(Global::PinFar, true, camera, &frame, None), [0., 0., -1.]);
        assert_eq!(nudge(Global::PinDown, true, camera, &frame, None), [0., -1., 0.]);
        let frame = Frame { metre: 100., ..frame };
        assert_eq!(nudge(Global::PinUp, false, camera, &frame, None), [0., 10., 0.]);
        assert_eq!(nudge(Global::PinRight, true, camera, &frame, None), [-100., 0., 0.]);
    }

    #[test]
    fn right_stays_right_on_a_mirrored_trainer_map() {
        let mut fitting = client::camera::Fitting::default();
        for i in 0..12 {
            let [x, y, z] = [100. + f64::from(i), 30., 250.];
            fitting.add([x, y, z], [-z as f32, x as f32, y as f32]);
        }
        let fit = fitting.fit(None).unwrap();
        let camera = Camera { at: [0.; 3], right: [1., 0., 0.], forward: [0., 1., 0.], up: 2, near: 0.1 };
        let frame = Frame::straight([0, 2, 1], Point { x: 0., y: 0. }, (0.001, 0.001));
        let step = nudge(Global::PinRight, true, camera, &frame, Some(fit));
        assert_eq!(step, [0., 0., -1.]);
        assert_eq!(fit.to_camera(step), camera.right);
    }

    #[test]
    fn a_ring_move_cancels_delete_and_remains_a_preview() {
        let mut draft = Draft::new(Place::Mine("pin".into()), [0.; 3]);
        let now = Instant::now();
        draft.press(Global::PinDelete, now, [0.; 3]);
        draft.move_to([1., 2., 3.]);
        assert_eq!(draft.at, [1., 2., 3.]);
        let frame = Frame { metre: 0.5, ..Frame::straight([0, 1, 2], Point { x: 0., y: 0. }, (0.001, 0.001)) };
        let [along, up] = draft.moved(&frame);
        assert_eq!(((along * 100.).round(), up), (447., 6.));
        assert!(!draft.confirming(now));
        assert_eq!(draft.press(Global::PinDelete, now, [0.; 3]), Change::Preview);
    }

    #[test]
    fn deletion_needs_two_fresh_presses_without_a_move() {
        let mut draft = Draft::new(Place::Mine("a".into()), [0.; 3]);
        let now = Instant::now();
        let mut press = |action, time| draft.press(action, time, [0.; 3]);
        assert_eq!(press(Global::PinDelete, now), Change::Preview);
        assert_eq!(press(Global::PinUp, now), Change::Preview);
        assert_eq!(press(Global::PinDelete, now), Change::Preview);
        assert_eq!(press(Global::PinDelete, now + CONFIRM), Change::Preview);
        assert_eq!(press(Global::PinDelete, now + CONFIRM), Change::Delete);
        assert_eq!(press(Global::PinCancel, now), Change::Cancel);
        assert_eq!(press(Global::PinSave, now), Change::Save);
    }
}
