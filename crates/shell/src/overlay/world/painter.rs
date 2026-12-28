//! Pins as marks: a marker with its tip on the place, and over it the name and how far it is.

use std::rc::Rc;

use client::camera::Fit;
use gpui_kit::App;
use model::{Map, WorldMark};

use super::{
    atlas::{Atlas, Key, Part},
    label::{self, UNDER},
};
use crate::{
    map::{Images, Standing},
    ui::text::digits,
};

/// The game's height that shows the marks at their own size; a taller one shows them larger.
const FULL_HD: f32 = 1080.;
/// Between a marker and its label.
const APART: f32 = 3.;

pub(super) struct Painter {
    pub scale: f32,
    map: Option<Rc<Map>>,
    pub images: Images,
    pub atlas: Atlas,
}

fn scale_of((_, height): (u32, u32)) -> f32 {
    (height as f32 / FULL_HD).max(1.)
}

impl Painter {
    pub fn new(size: (u32, u32), map: Option<&Rc<Map>>) -> Self {
        Self { scale: scale_of(size), map: map.cloned(), images: Images::default(), atlas: Atlas::default() }
    }

    /// What it made is for this frame of the game and this copy of the map, and there is room for more.
    pub fn serves(&self, size: (u32, u32), map: Option<&Rc<Map>>) -> bool {
        !self.atlas.full && self.scale == scale_of(size) && self.map.as_ref().map(Rc::as_ptr) == map.map(Rc::as_ptr)
    }

    /// `pins` are nearest first, the marks back to front.
    pub fn marks(&mut self, pins: &[Standing], fit: &Fit, cx: &App) -> Vec<WorldMark> {
        let mut marks = Vec::new();
        for pin in pins.iter().rev() {
            let at = fit.to_camera(pin.at);
            let mark =
                |Part { corner, size }: Part, anchor: [f32; 2]| WorldMark { at, corner, size, anchor: anchor.map(|at| at.round() as i16) };
            let (left, top) = (pin.tip.0 as f32, pin.tip.1 as f32);
            marks.extend(self.atlas.part(Key::Marker(pin.marker.id), || Some(pin.marker.clone())).map(|part| mark(part, [left, top])));
            let label = self.label(pin, cx);
            let width: u16 = label.iter().map(|part| part.size[0]).sum();
            let above = top + (APART * self.scale).round() + label::height(self.scale) as f32;
            let mut along = (f32::from(width) / 2.).round();
            for part in label {
                marks.push(mark(part, [along, above]));
                along -= f32::from(part.size[0]);
            }
        }
        marks
    }

    fn label(&mut self, pin: &Standing, cx: &App) -> Vec<Part> {
        let (scale, atlas) = (self.scale, &mut self.atlas);
        let mut parts = vec![atlas.part(Key::Name(pin.name.clone()), || label::name(&pin.name, scale, cx))];
        for digit in digits(cx, &pin.distance.round().to_string()).chars() {
            parts.push(atlas.part(Key::Digit(digit), || label::digit(digit, scale, cx)));
        }
        parts.push(atlas.part(Key::End, || label::end(scale, cx)));
        let inner = |Part { corner: [x, y], size: [width, height] }| Part { corner: [x + UNDER, y], size: [width - 2 * UNDER, height] };
        parts.into_iter().flatten().map(inner).collect()
    }
}
