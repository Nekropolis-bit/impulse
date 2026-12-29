//! Pins as marks: a marker with its tip on the place, and over it the name and how far it is.

use std::rc::Rc;

use client::camera::Fit;
use gpui_kit::App;
use model::{Map, Sprite, WorldAim, WorldDistance, WorldMark};

use super::{
    atlas::{Atlas, Key, Part},
    focus::camera_point,
    hints::Hints,
    label::{self, UNDER},
};
use crate::{
    map::{Images, Standing},
    ui::text::{Texts, digits},
};

/// The game's height that shows the marks at their own size; a taller one shows them larger.
const FULL_HD: f32 = 1080.;
/// Between a marker and its label.
const APART: f32 = 3.;
/// Between PIN THERE's ring and its number.
const BESIDE: f32 = 8.;

pub(super) struct Painter {
    pub scale: f32,
    map: Rc<Map>,
    language: u64,
    pub images: Images,
    pub atlas: Atlas,
    /// Of PIN THERE's ring: its edge's, its line's and the middle one.
    dots: Option<[Sprite; 3]>,
    /// Of its number: the plate's two ends, then the digits.
    number: Option<([Sprite; 2], [Sprite; 10])>,
    // Its pins were drawn once.
    begun: bool,
}

fn scale_of((_, height): (u32, u32)) -> f32 {
    (height as f32 / FULL_HD).max(1.)
}

impl Painter {
    pub fn new(size: (u32, u32), map: &Rc<Map>, cx: &App) -> Self {
        let scale = scale_of(size);
        let mut atlas = Atlas::new(scale);
        // Before the pins, which may take all the room.
        let mut dot = |which| {
            let image = label::dot(which, scale, cx)?;
            let Part { corner, size } = atlas.put(&image)?;
            Some(Sprite { corner, size, anchor: size.map(|side| side as i16 / 2) })
        };
        let dots = (|| Some([dot(0)?, dot(1)?, dot(2)?]))();
        let number = number(&mut atlas, scale, cx);
        let language = cx.global::<Texts>().revision();
        Self { scale, language, map: map.clone(), images: Images::default(), atlas, dots, number, begun: false }
    }

    /// What it made is for this frame of the game, this copy of the map and this `Texts::revision`, and there is room for more.
    pub fn serves(&self, size: (u32, u32), map: &Rc<Map>, language: u64) -> bool {
        !self.atlas.full && self.scale == scale_of(size) && self.holds(map) && self.language == language
    }

    pub fn holds(&self, map: &Rc<Map>) -> bool {
        Rc::ptr_eq(&self.map, map)
    }

    /// `pins` are nearest first, the marks back to front. No `fit`: their places are the camera's already.
    pub fn marks(&mut self, pins: &[Standing], fit: Option<&Fit>, focus: Option<usize>, hints: Hints, cx: &App) -> Vec<WorldMark> {
        let begun = std::mem::replace(&mut self.begun, true);
        // Reserve the frontmost pin first, even in a full atlas.
        let mut front = Vec::new();
        if let Some(index) = focus {
            let pin = &pins[index];
            front = self.pin(pin, fit, true, cx);
            hints.draw(pin, camera_point(pin.at, fit), &mut self.atlas, self.scale, &mut front, cx);
        }
        let mut marks: Vec<_> = pins
            .iter()
            .enumerate()
            .filter(|(i, _)| Some(*i) != focus)
            .map(|(_, pin)| self.pin(pin, fit, hints.settings.labels || pin.tracked, cx))
            .collect();
        self.atlas.full &= begun;
        marks.reverse();
        marks.push(front);
        marks.concat()
    }

    /// Where a pin would go no farther than `reach`, and the mouse button that puts it. `counted`: `WorldDistance`'s place and scale.
    pub fn aim(&self, at: [u32; 2], counted: Option<[[f32; 3]; 2]>, reach: f32, button: u8) -> Option<WorldAim> {
        let distance = self.number.zip(counted).map(|((ends, digits), [from, scale])| WorldDistance { ends, digits, from, scale });
        self.dots.map(|[edge, line, middle]| WorldAim { at, edge, line, middle, distance, reach, button })
    }

    fn pin(&mut self, pin: &Standing, fit: Option<&Fit>, labeled: bool, cx: &App) -> Vec<WorldMark> {
        let at = camera_point(pin.at, fit);
        let mark = |Part { corner, size }: Part, anchor: [f32; 2]| {
            let anchor = anchor.map(|at| at.round() as i16);
            WorldMark { at, sprite: Sprite { corner, size, anchor } }
        };
        let (left, top) = (pin.tip.0 as f32, pin.tip.1 as f32);
        let marker = self.atlas.part(Key::Marker(pin.marker.id), || Some(pin.marker.clone()));
        let label = if labeled { self.label(pin, cx) } else { Vec::new() };
        let width: u16 = label.iter().map(|part| part.size[0]).sum();
        let above = top + (APART * self.scale).round() + label::height(self.scale) as f32;
        let mut along = (f32::from(width) / 2.).round();
        let words = label.into_iter().map(|part| {
            let from = along;
            along -= f32::from(part.size[0]);
            mark(part, [from, above])
        });
        marker.map(|part| mark(part, [left, top])).into_iter().chain(words).collect()
    }

    fn label(&mut self, pin: &Standing, cx: &App) -> Vec<Part> {
        let (scale, atlas) = (self.scale, &mut self.atlas);
        let mut parts = vec![atlas.part(Key::Name(pin.name.clone()), || label::name(&pin.name, scale, cx))];
        for digit in digits(cx, &pin.distance.round().to_string()).chars() {
            parts.push(digit_part(atlas, digit, scale, cx));
        }
        parts.push(end_part(atlas, scale, cx));
        parts.into_iter().flatten().map(inner).collect()
    }
}

/// Of a label's piece what shows between its neighbours.
fn inner(Part { corner: [x, y], size: [width, height] }: Part) -> Part {
    Part { corner: [x + UNDER, y], size: [width - 2 * UNDER, height] }
}

fn digit_part(atlas: &mut Atlas, digit: char, scale: f32, cx: &App) -> Option<Part> {
    atlas.part(Key::Digit(digit), || label::digit(digit, scale, cx))
}

fn end_part(atlas: &mut Atlas, scale: f32, cx: &App) -> Option<Part> {
    atlas.part(Key::End, || label::edge(false, scale, cx))
}

fn number(atlas: &mut Atlas, scale: f32, cx: &App) -> Option<([Sprite; 2], [Sprite; 10])> {
    let anchor = [-(BESIDE * scale) as i16, label::height(scale) as i16 / 2];
    let sprite = |part| {
        let Part { corner, size } = inner(part);
        Sprite { corner, size, anchor }
    };
    let start = label::edge(true, scale, cx).and_then(|image| atlas.put(&image))?;
    let end = end_part(atlas, scale, cx)?;
    let digit = |digit| digit_part(atlas, digit, scale, cx).map(sprite);
    let digits: Vec<_> = digits(cx, "0123456789").chars().map(digit).collect::<Option<_>>()?;
    Some(([start, end].map(sprite), digits.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::fixture::blank;

    #[test]
    fn a_resize_a_language_or_a_full_atlas_asks_for_new_marks_of_the_same_map() {
        let (map, size) = (Rc::new(blank()), (1920, 1080));
        let atlas = Atlas::new(1.);
        let mut painter =
            Painter { scale: 1., map: map.clone(), language: 1, images: Images::default(), atlas, dots: None, number: None, begun: false };
        assert!(painter.serves(size, &map, 1) && painter.serves((1280, 720), &map, 1));
        assert!(!painter.serves((2560, 1440), &map, 1) && !painter.serves(size, &map, 2));
        painter.atlas.full = true;
        assert!(!painter.serves(size, &map, 1) && painter.holds(&map));
        assert!(!painter.holds(&Rc::new(blank())), "a new copy may lie otherwise");
    }
}
