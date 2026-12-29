//! A pin's label in pieces, so that a distance that changes draws nothing anew: the name, a digit after another, the end.

use std::sync::Arc;

use gpui_kit::{App, DevicePixels, RenderImage, SvgSize, SvgTextFont, size};

use crate::map::MarkerPalette;

const FAMILY: &str = "Segoe UI, sans-serif";
const HEIGHT: f32 = 22.;
const FONT: f32 = 13.;
const PAD: f32 = 8.;
const SPACE: f32 = 5.;
const ROUND: f32 = 5.;
const LONGEST: usize = 32;

/// How far a piece goes under its neighbour, on each side: the game's sampler mixes in a pixel beyond an edge.
pub(super) const UNDER: u16 = 1;

struct Words<'a> {
    text: &'a str,
    weight: &'a str,
    opacity: f32,
    /// From the piece's own edge.
    left: f32,
}

pub(super) fn height(scale: f32) -> u32 {
    (HEIGHT * scale).round() as u32
}

pub(super) fn name(name: &str, scale: f32, cx: &App) -> Option<Arc<RenderImage>> {
    let short = name.char_indices().nth(LONGEST).map(|(end, _)| format!("{}…", name[..end].trim_end()));
    let words = Words { text: short.as_deref().unwrap_or(name), weight: "600", opacity: 1., left: PAD * scale };
    let width = PAD * scale + wide(&words, scale, cx)? + SPACE * scale;
    piece(width, (true, false), Some(words), scale, cx)
}

pub(super) fn digit(digit: char, scale: f32, cx: &App) -> Option<Arc<RenderImage>> {
    let words = Words { text: &digit.to_string(), weight: "400", opacity: 0.75, left: 0. };
    piece(wide(&words, scale, cx)?, (false, false), Some(words), scale, cx)
}

/// Where a plate `starts`, else where it ends.
pub(super) fn edge(starts: bool, scale: f32, cx: &App) -> Option<Arc<RenderImage>> {
    piece(PAD * scale, (starts, !starts), None, scale, cx)
}

fn wide(words: &Words, scale: f32, cx: &App) -> Option<f32> {
    let font = SvgTextFont { family: FAMILY, size: FONT * scale, weight: words.weight, style: "normal" };
    cx.svg_renderer().measure_text_width(words.text, &font).ok()
}

/// `starts` and `ends` the label's plate, else the plate goes on beyond the piece.
fn piece(width: f32, (starts, ends): (bool, bool), words: Option<Words>, scale: f32, cx: &App) -> Option<Arc<RenderImage>> {
    let under = i32::from(UNDER);
    let (width, height) = (width.ceil() as i32 + 2 * under, height(scale) as i32);
    let from = if starts { under } else { -width };
    let to = if ends { width - under } else { 2 * width };
    let text = words.map_or_else(String::new, |Words { text, weight, opacity, left }| {
        let text = text.replace('&', "&#38;").replace('<', "&#60;");
        let (left, line, font) = (left + under as f32, (HEIGHT / 2. + FONT * 0.36) * scale, FONT * scale);
        format!(
            r##"<text xml:space="preserve" x="{left}" y="{line}" font-family="{FAMILY}" font-size="{font}" font-weight="{weight}" fill="#fff" fill-opacity="{opacity}">{text}</text>"##
        )
    });
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}"><rect x="{from}" width="{}" height="{height}" rx="{}" fill="#0b0d12" fill-opacity="0.8"/>{text}</svg>"##,
        to - from,
        ROUND * scale
    );
    drawn(&svg, (width, height), cx)
}

/// Of PIN THERE's ring, seen on snow and in the dark: one of its edge, one of its line and the one in the middle.
pub(super) fn dot(which: usize, scale: f32, cx: &App) -> Option<Arc<RenderImage>> {
    let accent = MarkerPalette::of(cx).accent;
    let (side, circles) = match which {
        0 => (8, r##"<circle r="3.5" fill="#0b0d12" fill-opacity="0.4"/>"##.to_owned()),
        1 => (5, format!(r##"<circle r="1.75" fill="#{accent:06x}"/>"##)),
        _ => (9, r##"<circle r="4" fill="#0b0d12" fill-opacity="0.7"/><circle r="2.5" fill="#fff"/>"##.to_owned()),
    };
    let half = f64::from(side) / 2.;
    let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-{half} -{half} {side} {side}">{circles}</svg>"##);
    let side = (side as f32 * scale).round() as i32;
    drawn(&svg, (side, side), cx)
}

pub(super) fn hint(cap: &str, action: &str, danger: bool, scale: f32, cx: &App) -> Option<Arc<RenderImage>> {
    let width = |text| wide(&Words { text, weight: "600", opacity: 1., left: 0. }, 1., cx);
    let key = width(cap)?.ceil() + 10.;
    let left = key + 11.;
    let w = (left + width(action)? + 9.).ceil();
    let color = if danger { 0xff998b } else { 0xc5f7ed };
    let escape = |text: &str| text.replace('&', "&#38;").replace('<', "&#60;");
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} 25">
        <rect width="{w}" height="25" rx="5" fill="#0b0d12" fill-opacity="0.94"/>
        <rect x="3" y="3" width="{key}" height="19" rx="3" fill="#{color:06x}"/>
        <g font-family="{FAMILY}" font-size="{FONT}" font-weight="600">
        <text x="8" y="17" fill="#0b0d12">{}</text><text x="{left}" y="17" fill="#fff">{}</text></g></svg>"##,
        escape(cap),
        escape(action)
    );
    drawn(&svg, ((w * scale).round() as i32, (25. * scale).round() as i32), cx)
}

pub(super) fn corners(edit: bool, scale: f32, cx: &App) -> Option<Arc<RenderImage>> {
    let (color, path) = if edit {
        (0xffd083, "M1 21h10m-5-5v10M43 21h10m-5-5v10M27 0v8M27 34v8")
    } else {
        (0xffffff, "M14 5H8v7m32-7h6v7M8 30v7h6m26 0h6v-7")
    };
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 54 42" fill="none">
        <path d="{path}" stroke="#080b12" stroke-width="4"/><path d="{path}" stroke="#{color:06x}" stroke-width="2"/></svg>"##
    );
    drawn(&svg, ((54. * scale).round() as i32, (42. * scale).round() as i32), cx)
}

fn drawn(svg: &str, (width, height): (i32, i32), cx: &App) -> Option<Arc<RenderImage>> {
    let renderer = cx.svg_renderer();
    let parsed = renderer.parse_svg(svg.as_bytes()).map_err(|e| log::debug!("a mark's picture: {e}")).ok()?;
    renderer.render_parsed(&parsed, SvgSize::ExactSize(size(DevicePixels(width), DevicePixels(height)))).ok()
}
