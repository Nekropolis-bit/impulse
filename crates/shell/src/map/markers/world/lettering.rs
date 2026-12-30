//! Text in pictures made of SVG, measured by what draws it.

use std::{borrow::Cow, sync::Arc};

use gpui_kit::{App, RenderImage, SvgTextFont};

use super::super::render;

pub const FAMILY: &str = "Segoe UI, sans-serif";

#[derive(Clone)]
pub struct Run<'a> {
    pub text: Cow<'a, str>,
    pub size: f32,
    pub weight: &'static str,
    pub opacity: f32,
    pub left: f32,
}

impl Run<'_> {
    /// In the middle of a line this `tall`.
    pub fn svg(&self, tall: f32) -> String {
        let &Self { size, weight, opacity, left, .. } = self;
        let (text, line) = (escaped(&self.text), tall / 2. + size * 0.36);
        format!(
            r##"<text xml:space="preserve" x="{left}" y="{line}" font-family="{FAMILY}" font-size="{size}" font-weight="{weight}" fill="#fff" fill-opacity="{opacity}">{text}</text>"##
        )
    }

    pub fn wide(&self, cx: &App) -> Option<f32> {
        self.measured(&self.text, cx)
    }

    fn measured(&self, text: &str, cx: &App) -> Option<f32> {
        let font = SvgTextFont { family: FAMILY, size: self.size, weight: self.weight, style: "normal" };
        cx.svg_renderer().measure_text_width(text, &font).ok()
    }

    /// Cut to `room`.
    pub fn within(mut self, room: f32, cx: &App) -> Self {
        let goes = |text: &str| self.measured(text, cx).is_none_or(|wide| wide <= room);
        if !goes(&self.text) {
            let cut = |end: usize| format!("{}…", self.text[..end].trim_end());
            let ends: Vec<_> = self.text.char_indices().map(|(end, _)| end).collect();
            let most = ends.partition_point(|&end| goes(&cut(end)));
            self.text = cut(ends[most.saturating_sub(1)]).into();
        }
        self
    }
}

pub fn escaped(text: &str) -> String {
    text.replace('&', "&#38;").replace('<', "&#60;").replace('>', "&#62;")
}

/// `size` in pixels.
pub fn drawn(svg: &str, [width, height]: [f32; 2], cx: &App) -> Option<Arc<RenderImage>> {
    render(svg, width.round() as u32, height.round() as u32, cx)
}

#[test]
fn no_text_ends_what_it_is_in() {
    assert_eq!(escaped("A]]>B & <C>"), "A]]&#62;B &#38; &#60;C&#62;");
}
