//! Pins as marks: `map` draws them, here their pictures go into the game's atlas, back to front.

use std::{iter::once, rc::Rc, sync::Arc};

use client::map::world::{Settings, Style};
use gpui_kit::{App, RenderImage, SharedString};
use model::{Map, Sprite, WorldAim, WorldDistance, WorldMark};

use super::{
    atlas::{Atlas, Key, Part},
    crowd::Spot,
    cues, road,
};
use crate::{
    map::{Detail, Figure, Images, Label, LabelAt, Line, LiveMap, Piece, Pose, Standing, UNDER, Word, height},
    ui::text::{Texts, digits},
};

/// The game's height that shows the marks at their own size; a taller one shows them larger.
const FULL_HD: f32 = 1080.;
/// The most of a name.
const ROOM: u16 = 240;
/// From the place down to what to hold.
const HOLD: f32 = 10.;
/// Between PIN THERE's ring and its number.
const BESIDE: f32 = 8.;

/// A pin as it is drawn.
pub(super) struct Shown<'a> {
    pub pin: &'a Standing,
    /// In the camera's world.
    pub at: [f32; 3],
    pub aimed: bool,
    /// `WorldMark::slack`.
    pub slack: f32,
    pub spot: Spot,
}

/// Next to the pin aimed at.
pub(super) enum Beside {
    /// The ways it may be moved.
    Road([Option<SharedString>; 6]),
    /// What to hold for the bar of keys.
    Hold(SharedString),
}

pub(super) struct Painter {
    /// Of the pins.
    pub scale: f32,
    /// Of PIN THERE's.
    ring: f32,
    map: Rc<Map>,
    language: u64,
    images: Images,
    pub atlas: Atlas,
    /// Of PIN THERE's ring: its edge's, its line's and the middle one.
    dots: Option<[Sprite; 3]>,
    /// Of its number: the plate's two ends, then the digits.
    number: Option<([Sprite; 2], [Sprite; 10])>,
    // Its pins were drawn once.
    begun: bool,
}

/// Of all that the user gives no size.
fn scale_of((_, height): (u32, u32)) -> f32 {
    (height as f32 / FULL_HD).max(1.)
}

impl Painter {
    /// `share`: `Settings::share`.
    pub fn new(size: (u32, u32), share: f32, map: &Rc<Map>, cx: &App) -> Self {
        let ring = scale_of(size);
        let scale = ring * share;
        let mut atlas = Atlas::new(scale);
        // Before the pins, which may take all the room.
        let mut dot = |which| {
            let image = cues::dot(which, ring, cx)?;
            let Part { corner, size } = atlas.put(&image)?;
            Some(Sprite { corner, size, anchor: size.map(|side| side as i16 / 2) })
        };
        let dots = (|| Some([dot(0)?, dot(1)?, dot(2)?]))();
        let number = number(&mut atlas, ring, cx);
        let language = cx.global::<Texts>().revision();
        Self { scale, ring, language, map: map.clone(), images: Images::default(), atlas, dots, number, begun: false }
    }

    /// What it made is for this frame of the game, this `Settings::share`, this copy of the map and this `Texts::revision`, and there
    /// is room for more.
    pub fn serves(&self, size: (u32, u32), share: f32, map: &Rc<Map>, language: u64) -> bool {
        !self.atlas.full && self.ring == scale_of(size) && self.scale == self.ring * share && self.holds(map) && self.language == language
    }

    pub fn holds(&self, map: &Rc<Map>) -> bool {
        Rc::ptr_eq(&self.map, map)
    }

    /// `pins` are nearest first, the marks back to front. `beside`: what goes with the one aimed at.
    pub fn marks(&mut self, pins: &[Shown], live: &LiveMap, settings: Settings, beside: Option<Beside>, cx: &App) -> Vec<WorldMark> {
        let begun = std::mem::replace(&mut self.begun, true);
        // The bar names the pin that is moved, and here its keys need the room.
        let labels = !matches!(beside, Some(Beside::Road(_)));
        // Reserve the frontmost pin first, even in a full atlas.
        let mut front = Vec::new();
        for shown in pins.iter().filter(|shown| shown.aimed) {
            front.extend(beside.as_ref().and_then(|beside| self.beside(beside, shown, cx)));
            front.extend(self.pin(shown, live, (settings, labels), cx));
        }
        let mut marks: Vec<_> =
            pins.iter().filter(|shown| !shown.aimed).map(|shown| self.pin(shown, live, (settings, labels), cx)).collect();
        self.atlas.full &= begun;
        marks.reverse();
        marks.push(front);
        marks.concat()
    }

    /// Where a pin would go no farther than `reach`. `counted`: `WorldDistance`'s place and scale.
    pub fn aim(&self, at: [u32; 2], counted: Option<[[f32; 3]; 2]>, reach: f32) -> Option<WorldAim> {
        let distance = self.number.zip(counted).map(|((ends, digits), [from, scale])| WorldDistance { ends, digits, from, scale });
        self.dots.map(|[edge, line, middle]| WorldAim { at, edge, line, middle, distance, reach })
    }

    fn beside(&mut self, beside: &Beside, &Shown { at, spot, .. }: &Shown, cx: &App) -> Option<WorldMark> {
        let scale = self.scale;
        let (part, [left, top]) = match beside {
            Beside::Road(keys) => (self.atlas.part(Key::Road(keys.clone()), || road::road(keys, scale, cx))?, road::tip()),
            Beside::Hold(keys) => {
                let part = self.atlas.part(Key::Hold(keys.clone()), || cues::hold(keys, scale, cx))?;
                // Under the pin, or under all the flags.
                (part, [f32::from(part.size[0]) / scale / 2. - spot.shift[0], -HOLD])
            }
        };
        let anchor = [left, top].map(|at| (at * scale).round() as i16);
        Some(WorldMark { at, sprite: Sprite { corner: part.corner, size: part.size, anchor }, slack: 0. })
    }

    /// A pin of the map as the bar of keys shows it: in a style of its height.
    pub fn face(&mut self, pin: &Standing, live: &LiveMap, cx: &App) -> Option<Arc<RenderImage>> {
        Some(self.images.world(pin.marker, live.icon(pin.face.as_ref(), cx), (Style::Round, Detail::Full), self.scale, cx)?.0)
    }

    fn pin(
        &mut self,
        &Shown { pin, at, aimed, slack, spot: Spot { shift, count, parted, .. } }: &Shown,
        live: &LiveMap,
        (settings, labels): (Settings, bool),
        cx: &App,
    ) -> Vec<WorldMark> {
        let pose = Pose { distance: pin.distance, tracked: pin.tracked(), aimed, count, parted };
        let group = || (LabelAt::of(settings.style) == LabelAt::Beside).then(|| live.group(&pin.place, cx))?;
        let name = || (pin.name.clone(), group());
        let label = (labels && pose.named(&settings)).then(|| Label {
            name: (!pose.brief(&settings)).then(name),
            room: ROOM,
            distance: pin.distance,
        });
        let icon = live.icon(pin.face.as_ref(), cx);
        let figure = Figure { style: settings.style, detail: pose.detail(&settings), marker: pin.marker, icon, count, label };
        let Some(drawn) = self.images.figure(&figure, self.scale, cx) else { return Vec::new() };
        let shift = shift.map(|by| by * self.scale);
        let mut mark = |Piece { image, at: from, under }: Piece| {
            let part = self.atlas.part(Key::Piece(image.id), || Some(image))?.inner(under);
            let anchor = [0, 1].map(|side| -(from[side] + shift[side]).round() as i16);
            Some(WorldMark { at, sprite: Sprite { corner: part.corner, size: part.size, anchor }, slack })
        };
        let mut marks: Vec<_> = once(drawn.marker).chain(drawn.count).filter_map(&mut mark).collect();
        // In a full atlas no label rather than a half.
        marks.extend(drawn.label.into_iter().map(mark).collect::<Option<Vec<_>>>().unwrap_or_default());
        marks
    }
}

fn number(atlas: &mut Atlas, scale: f32, cx: &App) -> Option<([Sprite; 2], [Sprite; 10])> {
    let anchor = [-(BESIDE * scale) as i16, height(scale) as i16 / 2];
    let mut sprite = |word: Word| {
        let Part { corner, size } = atlas.put(word.draw(scale, cx)?.as_ref())?.inner(UNDER);
        Some(Sprite { corner, size, anchor })
    };
    let ends = [sprite(Word::Start)?, sprite(Word::End)?];
    let digits: Vec<_> = digits(cx, "0123456789").chars().map(|digit| sprite(Word::Digit(Line::Label, digit))).collect::<Option<_>>()?;
    Some((ends, digits.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::fixture::blank;

    #[test]
    fn a_resize_another_size_a_language_or_a_full_atlas_asks_for_new_marks_of_the_same_map() {
        let (map, size) = (Rc::new(blank()), (1920, 1080));
        let atlas = Atlas::new(1.);
        let mut painter = Painter {
            scale: 1.,
            ring: 1.,
            map: map.clone(),
            language: 1,
            images: Images::default(),
            atlas,
            dots: None,
            number: None,
            begun: false,
        };
        assert!(painter.serves(size, 1., &map, 1) && painter.serves((1280, 720), 1., &map, 1));
        assert!(
            !painter.serves((2560, 1440), 1., &map, 1)
                && !painter.serves(size, 1.25, &map, 1)
                && !painter.serves((2560, 1440), 0.75, &map, 1)
                && !painter.serves(size, 1., &map, 2)
        );
        painter.atlas.full = true;
        assert!(!painter.serves(size, 1., &map, 1) && painter.holds(&map));
        assert!(!painter.holds(&Rc::new(blank())), "a new copy may lie otherwise");
    }
}
