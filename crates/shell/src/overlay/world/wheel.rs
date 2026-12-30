//! The wheel: held open on the pin aimed at, it takes the game's input, and the way the mouse goes picks what to do with the pin. Only
//! inside the game: over it nothing would keep the mouse from it. Off its ring, in the middle or outside, nothing is picked.

use client::{
    bindings::Global,
    map::{Place, world::Help},
};
use gpui_kit::{App, Context};
use overlay_window::{HWND, place};

use super::WorldPins;
use crate::overlay::{
    Playing,
    cards::wheel::{INNER, OUTER, SIDE},
    in_game::WHEEL_LAYER,
};

pub(in crate::overlay) struct Wheel {
    place: Place,
    /// Of what `Sight::can` offers now.
    pub pick: Option<Global>,
    // The monitor's, that it is drawn by.
    scale: f32,
}

/// Which of the ring's `count` parts is at `x`, `y` from its middle: the first has its own at the top, the rest follow clockwise.
fn part([x, y]: [f32; 2], count: usize) -> Option<usize> {
    let turn = x.atan2(-y) / std::f32::consts::TAU * count as f32;
    (count > 0 && (INNER..=OUTER).contains(&x.hypot(y))).then(|| turn.round().rem_euclid(count as f32) as usize)
}

impl WorldPins {
    pub fn wheel(&self) -> Option<&Wheel> {
        self.wheel.as_ref()
    }

    pub(super) fn held_by_wheel(&self) -> Option<&Place> {
        self.wheel.as_ref().map(|wheel| &wheel.place)
    }

    /// It tells what may be done with a pin, in place of the bar.
    pub(super) fn wheels(&self, cx: &App) -> bool {
        let in_game = self.in_game.read(cx);
        let opens = self.settings.read(cx).prefs().world.help == Help::Wheel && self.layer.read(cx).key(Global::PinWheel).is_some();
        opens && in_game.size().is_some() && !in_game.world_over()
    }

    pub fn open_wheel(&mut self, cx: &mut Context<Self>) {
        let Some((place, sight)) = self.focus.as_ref().map(|(place, _)| place.clone()).zip(self.sight.as_ref()) else { return };
        if sight.can.is_empty() || self.wheel.is_some() || self.edit.is_some() || self.aim.is_some() || !self.wheels(cx) {
            return;
        }
        let Playing::Front(game) = self.layer.read(cx).playing else { return };
        let Some(scale) = place::monitor(game).map(|monitor| monitor.scale) else { return };
        self.wheel = Some(Wheel { place, pick: None, scale });
        if let Some(layers) = self.in_game.read(cx).layers() {
            layers.interact(WHEEL_LAYER, true);
            layers.block(true);
        }
        // The game may have left its hidden cursor at an edge, with no way on.
        if let Some(middle) = self.middle(game, cx) {
            foreground::move_cursor(game, middle);
        }
        self.show(cx);
        cx.notify();
    }

    /// Of the wheel, in the window of the `game`, which may draw a frame of another size.
    fn middle(&self, game: HWND, cx: &App) -> Option<[i32; 2]> {
        let ([x, y], area) = (self.aimed(cx)?, place::area(game)?);
        let (width, height) = self.in_game.read(cx).scene()?.frame()?;
        Some([x * area.width / width.max(1), y * area.height / height.max(1)].map(|at| at as i32))
    }

    /// The mouse went to `at` of the wheel's layer.
    pub(super) fn turn_wheel(&mut self, at: [i32; 2], cx: &mut Context<Self>) {
        let Some((wheel, sight)) = self.wheel.as_mut().zip(self.sight.as_ref()) else { return };
        let from_middle = at.map(|at| at as f32 / wheel.scale - SIDE / 2.);
        let pick = part(from_middle, sight.can.len()).map(|at| sight.can[at].0);
        if wheel.pick != pick {
            wheel.pick = pick;
            cx.notify();
        }
    }

    /// `acts`: does what is picked, to the pin it opened on.
    pub(super) fn close_wheel(&mut self, acts: bool, cx: &mut Context<Self>) {
        if acts && self.wheel.is_some() {
            // The pick may be gone since the last tick.
            self.show(cx);
            // Still open, it holds the pin under the crosshair.
            if let Some(pick) = self.wheel.as_ref().and_then(|wheel| wheel.pick) {
                self.press(pick, cx);
            }
        }
        if self.wheel.take().is_some() {
            if let Some(layers) = self.in_game.read(cx).layers() {
                layers.block(false);
                layers.interact(WHEEL_LAYER, false);
            }
            self.show(cx);
            cx.notify();
        }
    }
}

#[test]
fn the_parts_share_the_whole_ring_and_none_is_picked_off_it() {
    let picks = |count| [[0., -80.], [80., 10.], [-5., 80.], [-80., -10.], [10., -40.], [100., 90.]].map(|at| part(at, count));
    assert_eq!(picks(4), [Some(0), Some(1), Some(2), Some(3), None, None]);
    assert_eq!(picks(3), [Some(0), Some(1), Some(2), Some(2), None, None]);
    assert_eq!(picks(1), [Some(0), Some(0), Some(0), Some(0), None, None]);
    assert_eq!(picks(0), [None; 6]);
}
