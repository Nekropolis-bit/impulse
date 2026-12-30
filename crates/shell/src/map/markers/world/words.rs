//! The pieces of a pin's label, each drawn once: a distance that changes draws nothing anew.

use std::sync::Arc;

use gpui_kit::{App, RenderImage, SharedString};

use super::lettering::{Run, drawn};
use crate::ui::text::metre;

/// How far a piece of a plate goes under its neighbour, on each side: the game's sampler mixes in a pixel beyond an edge.
pub const UNDER: u16 = 1;

#[derive(PartialEq, Eq, Hash)]
pub enum Word {
    /// How many a pin stands for.
    Count(SharedString),
    /// A plate's ends; a name begins it as well. Names and groups are with the room they have.
    Start,
    End,
    Name(SharedString, u16),
    Group(SharedString, u16),
    Digit(Line, char),
    /// By `Texts::revision`.
    Metre(Line, u64),
    Flag {
        name: Option<(SharedString, u16)>,
        fill: u32,
        /// Of the line under the name, in pixels.
        long: u16,
    },
}

/// What a number is on.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Line {
    /// It has its part of the plate.
    Label,
    Flag,
}

/// Of a label.
const HEIGHT: f32 = 22.;
const FONT: f32 = 13.;
const SMALL: f32 = 11.;
const PAD: f32 = HEIGHT / 2.;
/// After its name.
const SPACE: f32 = 8.;

/// Of the pin's color, along its edge.
const BAR: f32 = 3.;
const FLAG_PAD: f32 = 8.;
const NAME: f32 = 20.;
pub(super) const DETAIL: f32 = 15.;
/// From a flag's edge to its words.
pub(super) const INSET: f32 = BAR + FLAG_PAD;

impl Word {
    pub fn draw(&self, scale: f32, cx: &App) -> Option<Arc<RenderImage>> {
        match self {
            Self::Count(count) => shoulder(count, scale, cx),
            Self::Start => plate([true, false], None, scale, cx),
            Self::End => plate([false, true], None, scale, cx),
            Self::Name(name, room) => {
                let words = Run { text: (&**name).into(), size: FONT * scale, weight: "600", opacity: 1., left: PAD * scale };
                plate([true, false], Some((words.within(f32::from(*room) * scale, cx), SPACE)), scale, cx)
            }
            Self::Group(group, room) => {
                let group = faint(&**group, SMALL).within(f32::from(*room), cx);
                detail(format!("{}\u{a0}·", group.text), 4., scale, cx)
            }
            Self::Digit(line, digit) => line.number(digit.to_string(), scale, cx),
            Self::Metre(line, _) => line.number(metre(cx), scale, cx),
            Self::Flag { name, fill, long } => flag(name.as_ref(), *fill, f32::from(*long) / scale, scale, cx),
        }
    }
}

impl Line {
    fn number(self, text: String, scale: f32, cx: &App) -> Option<Arc<RenderImage>> {
        match self {
            Self::Label => plate([false; 2], Some((faint(text, FONT * scale), 0.)), scale, cx),
            Self::Flag => detail(text, 0., scale, cx),
        }
    }
}

fn faint<'a>(text: impl Into<std::borrow::Cow<'a, str>>, size: f32) -> Run<'a> {
    Run { text: text.into(), size, weight: "400", opacity: 0.75, left: 0. }
}

/// Of a label, in pixels.
pub fn height(scale: f32) -> f32 {
    (HEIGHT * scale).round()
}

/// A part of a label: which of its ends are the plate's own, and its words with the space after them. Elsewhere the plate goes on.
fn plate([starts, ends]: [bool; 2], words: Option<(Run, f32)>, scale: f32, cx: &App) -> Option<Arc<RenderImage>> {
    let under = f32::from(UNDER);
    let wide = match &words {
        Some((words, after)) => words.left + words.wide(cx)? + after * scale,
        None => PAD * scale,
    };
    let (width, height) = (wide.ceil() + 2. * under, height(scale));
    let from = if starts { under } else { -height };
    let to = if ends { width - under } else { width + height };
    let text = words.map_or_else(String::new, |(words, _)| Run { left: words.left + under, ..words }.svg(HEIGHT * scale));
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}"><rect x="{from}" width="{}" height="{height}" rx="{}" fill="#0b0d12" fill-opacity="0.8"/>{text}</svg>"##,
        to - from,
        height / 2.
    );
    drawn(&svg, [width, height], cx)
}

/// On a pin's shoulder.
fn shoulder(count: &str, scale: f32, cx: &App) -> Option<Arc<RenderImage>> {
    let words = Run { text: count.into(), size: SMALL, weight: "700", opacity: 1., left: 0. };
    let (wide, height) = (words.wide(cx)?, 17.);
    let width = (wide + 9.).max(height);
    let words = Run { left: (width - wide) / 2., ..words };
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}"><rect x="0.5" y="0.5" width="{}" height="16" rx="8" fill="#080b12" stroke="#fff" stroke-opacity="0.4"/>{}</svg>"##,
        width - 1.,
        words.svg(height)
    );
    drawn(&svg, [width, height].map(|side| side * scale), cx)
}

/// With two lines, or with one.
pub(super) fn flag_height(named: bool) -> f32 {
    if named { 34. } else { 22. }
}

/// With its name on it, and room for a line as `long` under it.
fn flag(name: Option<&(SharedString, u16)>, fill: u32, long: f32, scale: f32, cx: &App) -> Option<Arc<RenderImage>> {
    let words = name.map(|(name, room)| {
        let words = Run { text: (&**name).into(), size: FONT, weight: "600", opacity: 1., left: INSET };
        words.within(f32::from(*room), cx)
    });
    let height = flag_height(name.is_some());
    let wide = words.as_ref().map_or(Some(0.), |words| words.wide(cx))?;
    let width = INSET + wide.max(long) + FLAG_PAD;
    let body = format!(
        r##"<path d="M2 0H{}a8 8 0 0 1 8 8V{}a8 8 0 0 1-8 8H2a2 2 0 0 1-2-2V2a2 2 0 0 1 2-2Z" fill="#0b0d12" fill-opacity="0.8"/><path d="M{BAR} 0H2a2 2 0 0 0-2 2V{}a2 2 0 0 0 2 2H{BAR}Z" fill="#{fill:06x}"/>{}"##,
        width - 8.,
        height - 8.,
        height - 2.,
        words.map_or_else(String::new, |words| words.svg(NAME))
    );
    clear([width, height], &body, scale, cx)
}

/// Words of a flag's lower line.
fn detail(text: String, after: f32, scale: f32, cx: &App) -> Option<Arc<RenderImage>> {
    let words = faint(text, SMALL);
    clear([words.wide(cx)? + after, DETAIL], &words.svg(DETAIL), scale, cx)
}

/// On whole pixels, with nothing behind it.
fn clear(size: [f32; 2], body: &str, scale: f32, cx: &App) -> Option<Arc<RenderImage>> {
    let [width, height] = size.map(|side| (side * scale).ceil());
    let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {} {}">{body}</svg>"##, width / scale, height / scale);
    drawn(&svg, [width, height], cx)
}
