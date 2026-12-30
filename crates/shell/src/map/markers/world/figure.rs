//! A pin put together: its marker, how many it stands for, and its label over it or, as a flag, beside it.

use std::{iter::once, sync::Arc};

use client::map::world::Style;
use gpui_kit::{App, RenderImage, SharedString};

use super::{
    super::{GroupIcon, Images, Key, Marker},
    Art, Detail, LabelAt, Line, On, UNDER, Word, head, height,
    words::{DETAIL, INSET, flag_height},
};
use crate::ui::text::{Texts, digits};

pub struct Figure<'a> {
    pub style: Style,
    pub detail: Detail,
    pub marker: Marker,
    pub icon: GroupIcon<'a>,
    pub count: usize,
    pub label: Option<Label>,
}

pub struct Label {
    /// With its group, which only a flag tells.
    pub name: Option<(SharedString, Option<SharedString>)>,
    /// The most of a line before the label is scaled; in a flag a group shares its own with the distance.
    pub room: u16,
    /// Metres.
    pub distance: f64,
}

/// Of a pin's picture.
pub struct Piece {
    pub image: Arc<RenderImage>,
    /// Its corner from the pin's place, to the right and down, in pixels.
    pub at: [f32; 2],
    /// So much of it on the left and on the right is not to be seen.
    pub under: u16,
}

pub struct Drawn {
    pub marker: Piece,
    pub count: Option<Piece>,
    /// All of them, or it is not a label.
    pub label: Vec<Piece>,
}

/// Between a marker and its label.
const APART: f32 = 2.;
/// Between a flag's marker and the rest of it.
const GAP: f32 = 3.;
/// Of a flag's upper line.
const UPPER: f32 = 16.;
/// How far a count goes beyond the icon, and how high it is above the icon's middle.
const COUNT: [f32; 2] = [13., 4.];

impl Piece {
    /// Of it that is seen.
    pub fn size(&self) -> [f32; 2] {
        let size = self.image.size(0);
        [size.width.0 as f32 - 2. * f32::from(self.under), size.height.0 as f32]
    }
}

/// What a label over a pin of this `share` takes above it.
pub fn above(share: f32) -> f32 {
    APART * share + height(share)
}

impl Images {
    pub fn figure(&mut self, figure: &Figure, scale: f32, cx: &App) -> Option<Drawn> {
        let &Figure { style, detail, marker, icon, count, ref label } = figure;
        let (image, tip) = self.world(marker, icon, (style, detail), scale, cx)?;
        let [half, up] = head(style, detail).map(|side| side * scale);
        let at = LabelAt::of(style);
        let count = self.count(count, scale, cx).map(|count| {
            let ([width, height], beyond) = (count.size(), half + COUNT[0] * scale);
            // On the shoulder no flag is at.
            let left = if at == LabelAt::Beside { -beyond } else { beyond - width };
            Piece { at: [left, -height - up - COUNT[1] * scale], ..count }
        });
        let label = label.as_ref().and_then(|label| match at {
            LabelAt::Above => self.above(label, tip[1], scale, cx),
            LabelAt::Beside => {
                // A smaller marker has a smaller flag.
                let share = (half / (head(style, Detail::Full)[0] * scale)).min(1.);
                let right = Art::of(On::Place(style, detail)).right() * scale;
                self.beside(label, marker.fill, [right, -up], scale * share, cx)
            }
        });
        let marker = Piece { image, at: tip.map(|at| -at), under: 0 };
        Some(Drawn { marker, count, label: label.unwrap_or_default() })
    }

    /// Over a body that has the icon on it: the count and the label.
    pub fn banner(&mut self, count: usize, label: Option<&Label>, scale: f32, cx: &App) -> (Option<Piece>, Vec<Piece>) {
        let count = self.count(count, scale, cx).map(|count| {
            let [width, height] = count.size();
            Piece { at: [-(width / 2.).round(), -(APART * scale).round() - height], ..count }
        });
        let tall = count.as_ref().map_or(0., |count| -count.at[1]);
        let label = label.and_then(|label| self.above(label, tall, scale, cx));
        (count, label.unwrap_or_default())
    }

    /// Of more than one.
    fn count(&mut self, count: usize, scale: f32, cx: &App) -> Option<Piece> {
        let count = (count > 1).then(|| Word::Count(digits(cx, &count.to_string()).into()))?;
        Some(Piece { image: self.word(count, scale, cx)?, at: [0.; 2], under: 0 })
    }

    /// In the middle, over a marker `tall` pixels high.
    fn above(&mut self, label: &Label, tall: f32, scale: f32, cx: &App) -> Option<Vec<Piece>> {
        let start = label.name.as_ref().map_or(Word::Start, |(name, _)| Word::Name(name.clone(), label.room));
        let words = once(start).chain(number(Line::Label, label.distance, cx)).chain(once(Word::End));
        let top = -(tall + (APART * scale).round() + height(scale));
        let mut pieces = self.row(words, [0., top], UNDER, scale, cx)?;
        let half = (wide(&pieces) / 2.).round();
        pieces.iter_mut().for_each(|piece| piece.at[0] -= half);
        Some(pieces)
    }

    /// `from` the middle of the marker's right edge.
    fn beside(&mut self, label: &Label, fill: u32, [left, middle]: [f32; 2], scale: f32, cx: &App) -> Option<Vec<Piece>> {
        let Label { ref name, room, distance } = *label;
        let (name, group) = name.clone().unzip();
        let tall = flag_height(name.is_some());
        let top = if name.is_some() { UPPER } else { (tall - DETAIL) / 2. };
        let taken = wide(&self.row(number(Line::Flag, distance, cx), [0.; 2], 0, scale, cx)?) / scale;
        let group = group.flatten().map(|group| Word::Group(group, room.saturating_sub(taken.ceil() as u16)));
        let words = group.into_iter().chain(number(Line::Flag, distance, cx));
        let from = [left + (GAP + INSET) * scale, middle + (top - tall / 2.) * scale];
        let line = self.row(words, from, 0, scale, cx)?;
        let flag = Word::Flag { name: name.map(|name| (name, room)), fill, long: wide(&line) as u16 };
        let image = self.word(flag, scale, cx)?;
        let flag = Piece { image, at: [left + GAP * scale, middle - tall / 2. * scale], under: 0 };
        Some(once(flag).chain(line).collect())
    }

    /// One after another.
    fn row(
        &mut self,
        words: impl Iterator<Item = Word>,
        [mut left, top]: [f32; 2],
        under: u16,
        scale: f32,
        cx: &App,
    ) -> Option<Vec<Piece>> {
        words
            .map(|word| {
                let piece = Piece { image: self.word(word, scale, cx)?, at: [left, top], under };
                left += piece.size()[0];
                Some(piece)
            })
            .collect()
    }

    fn word(&mut self, word: Word, scale: f32, cx: &App) -> Option<Arc<RenderImage>> {
        let key = Key::Word(word, scale.to_bits());
        let draw = |key: &Key| if let Key::Word(word, _) = key { word.draw(scale, cx) } else { None };
        self.made.entry(key).or_insert_with_key(draw).clone()
    }
}

fn wide(pieces: &[Piece]) -> f32 {
    pieces.iter().map(|piece| piece.size()[0]).sum()
}

fn number(line: Line, distance: f64, cx: &App) -> impl Iterator<Item = Word> {
    let digits: Vec<_> = digits(cx, &distance.round().to_string()).chars().collect();
    let metre = Word::Metre(line, cx.global::<Texts>().revision());
    digits.into_iter().map(move |digit| Word::Digit(line, digit)).chain(once(metre))
}
