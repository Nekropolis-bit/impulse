//! Pins that lie one way from the camera stand as one. By the way and not by the picture: a turn regroups nothing. At the crosshair
//! they part, whatever they are, to be aimed at one by one: a map may have several at the very same place.

/// A pixel or so more than an icon is wide, at the full height of `painter::FULL_HD`.
pub(super) const CLOSE: f32 = 27.;
/// So near the crosshair they part.
const NEAR: f32 = 62.;
/// Between two that parted.
const STEP: f32 = 46.;
/// How many part: the last stands for the rest.
const MOST: usize = 8;

/// A pin as the camera has it.
pub(super) struct Seen {
    pub at: [f32; 3],
    /// `None`: out of the frame. One there would take those at the frame's edge along.
    pub pixel: Option<[f32; 2]>,
    /// So many pixels over that and to each side it is aimed at too.
    pub head: f32,
    pub half: f32,
    /// It stands only for those of its own; `None`: for itself.
    pub kind: Option<bool>,
    /// The tracked one: those that part take its place, for its body tells more.
    pub sought: bool,
}

pub(super) struct Aim {
    pub at: [f32; 2],
    pub scale: f32,
    /// They part one over another; else side by side.
    pub column: bool,
    /// A pin of those that parted before.
    pub held: Option<usize>,
    /// They stay so, wherever the aim is now.
    pub stays: bool,
}

/// Where a pin stands, and for how many.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spot {
    pub pin: usize,
    /// The pin whose place it takes.
    pub place: usize,
    /// From there to the right and down, at the full height of `painter::FULL_HD`.
    pub shift: [f32; 2],
    pub count: usize,
    /// Next to others of its way.
    pub parted: bool,
}

impl Spot {
    pub fn alone(pin: usize) -> Self {
        Self { pin, place: pin, shift: [0.; 2], count: 1, parted: false }
    }
}

/// `pins` are nearest first, and so are the spots, after those that parted. `angle`: its tangent, seen from the `eye`.
pub(super) fn arranged(pins: &[Seen], eye: Option<[f32; 3]>, angle: f32, aim: Option<Aim>) -> Vec<Spot> {
    let all = pins.iter().enumerate().map(|(pin, seen)| (pin, seen.at, seen.pixel.map(|_| true)));
    let (column, parted) = aim.map_or_else(Default::default, |aim| (aim.column, parting(pins, crowd(all, eye, angle), &aim)));
    let slots = parted.len().min(MOST);
    let mut spots: Vec<_> = (0..slots)
        .map(|slot| Spot {
            pin: parted[slot],
            place: parted[0],
            shift: shift(slot, slots, column),
            count: if slot + 1 == slots { parted.len() - slot } else { 1 },
            parted: true,
        })
        .collect();
    let rest = pins.iter().enumerate().filter(|(pin, _)| !parted.contains(pin));
    let rest = rest.map(|(pin, seen)| (pin, seen.at, seen.pixel.and(seen.kind)));
    let whole = |way: Vec<usize>| Spot { count: way.len(), ..Spot::alone(way[0]) };
    spots.extend(crowd(rest, eye, angle).into_iter().map(whole));
    spots
}

fn shift(slot: usize, slots: usize, column: bool) -> [f32; 2] {
    if column { [0., slot as f32 * -STEP] } else { [(slot as f32 - (slots - 1) as f32 / 2.) * STEP, 0.] }
}

/// The pins of the one way of `ways` that part: only one, or they would lie on each other.
fn parting(pins: &[Seen], ways: Vec<Vec<usize>>, aim: &Aim) -> Vec<usize> {
    let parts = ways.into_iter().filter(|way| way.len() > 1).filter_map(|mut way| {
        // By the place: a step of the player's may change which is nearest. First one with a body, for all stand over it.
        let order = |pin: usize| (!pins[pin].sought, pins[pin].head <= 0., pins[pin].at);
        way.sort_by(|&a, &b| order(a).partial_cmp(&order(b)).unwrap_or(std::cmp::Ordering::Equal));
        let (&Seen { pixel, head, half, .. }, slots) = (&pins[way[0]], way.len().min(MOST));
        let [x, y] = pixel?;
        let away = |[along, down]: [f32; 2]| {
            let [aside, below] = [x + along * aim.scale - aim.at[0], y + down * aim.scale - aim.at[1]];
            (aside - aside.clamp(-half, half)).hypot(below - below.clamp(0., head))
        };
        let held = aim.held.is_some_and(|held| way.contains(&held));
        let from_place = away([0.; 2]);
        let near = if held { (0..slots).map(|slot| away(shift(slot, slots, aim.column))).fold(from_place, f32::min) } else { from_place };
        (near < NEAR * aim.scale || held && aim.stays).then_some((!held, near, way))
    });
    parts.min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))).map(|(.., way)| way).unwrap_or_default()
}

struct Head {
    way: [f32; 3],
    kind: Option<bool>,
    pins: Vec<usize>,
}

/// `points`, nearest first, by their way: the nearest of each kind leads.
fn crowd(points: impl Iterator<Item = (usize, [f32; 3], Option<bool>)>, eye: Option<[f32; 3]>, angle: f32) -> Vec<Vec<usize>> {
    let least = angle.atan().cos();
    let mut heads: Vec<Head> = Vec::new();
    for (pin, point, kind) in points {
        if kind.is_none() {
            heads.push(Head { way: [0.; 3], kind, pins: vec![pin] });
            continue;
        }
        let way = eye.map_or([0.; 3], |eye| unit([0, 1, 2].map(|i| point[i] - eye[i])));
        let near = |head: &&mut Head| head.kind == kind && dot(head.way, way) > least;
        match heads.iter_mut().find(near) {
            Some(head) => head.pins.push(pin),
            None => heads.push(Head { way, kind, pins: vec![pin] }),
        }
    }
    heads.into_iter().map(|head| head.pins).collect()
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|i| a[i] * b[i]).sum()
}

fn unit(way: [f32; 3]) -> [f32; 3] {
    let long = dot(way, way).sqrt();
    way.map(|part| part / long)
}

#[cfg(test)]
mod tests {
    use super::*;

    const EYE: [f32; 3] = [100., 0., 5.];

    /// `x` to the right of the way ahead, which is at 500, 300 of the picture.
    fn seen(x: f32, y: f32, kind: Option<bool>) -> Seen {
        Seen { at: [100. + x, y, 5.], pixel: (y > 0.).then(|| [500. + 1000. * x / y, 300.]), head: 0., half: 0., kind, sought: false }
    }

    fn aim(x: f32, held: Option<usize>) -> Option<Aim> {
        Some(Aim { at: [x, 300.], scale: 1., column: false, held, stays: false })
    }

    fn told(spots: &[Spot]) -> Vec<(usize, f32, usize)> {
        spots.iter().map(|spot| (spot.pin, spot.shift[0], spot.count)).collect()
    }

    #[test]
    fn the_nearest_stands_for_its_own_kind_one_way() {
        let pins = [
            seen(0., 10., Some(false)),
            seen(0.1, 40., Some(false)),
            seen(0.2, 50., Some(true)),
            seen(0., 60., None),
            seen(3., 60., Some(false)),
            seen(0., -20., Some(false)),
            seen(0.5, 70., Some(false)),
        ];
        let spots = |eye| told(&arranged(&pins, eye, 0.026, None));
        assert_eq!(spots(Some(EYE)), [(0, 0., 3), (2, 0., 1), (3, 0., 1), (4, 0., 1), (5, 0., 1)]);
        assert_eq!(spots(None).len(), 7, "no camera, no groups");
    }

    #[test]
    fn those_of_one_place_part_at_the_crosshair_whatever_they_are() {
        let pins = [seen(0., 10., Some(false)), seen(0., 10., Some(true)), seen(0., 10., None), seen(3., 10., None)];
        let spots = |aim| told(&arranged(&pins, Some(EYE), 0.026, aim));
        assert_eq!(spots(aim(540., None)), [(0, -46., 1), (1, 0., 1), (2, 46., 1), (3, 0., 1)]);
        assert_eq!(spots(aim(565., None)).len(), 4);
        assert!(spots(aim(565., None)).iter().all(|(_, shift, _)| *shift == 0.), "farther they stay");
        assert_eq!(spots(aim(605., Some(2)))[2], (2, 46., 1), "till the aim leaves the last of them");
    }

    #[test]
    fn those_with_a_body_part_anywhere_on_it() {
        let parts = |(head, half), at| {
            let pins = [(); 2].map(|()| Seen { head, half, ..seen(0., 10., None) });
            arranged(&pins, Some(EYE), 0.026, Some(Aim { at, ..aim(500., None).unwrap() }))[0].parted
        };
        assert_eq!([[500., 239.], [500., 237.]].map(|at| parts((0., 0.), at)), [true, false]);
        let body = [[500., 100.], [500., 39.], [500., 37.], [600., 100.], [641., 100.], [643., 100.]].map(|at| parts((200., 80.), at));
        assert_eq!(body, [true, true, false, true, true, false]);
    }

    #[test]
    fn those_that_part_take_the_place_of_the_tracked_one_or_of_one_with_a_body() {
        let place = |bodies: [(f32, bool); 3]| {
            let pins = bodies.map(|(head, sought)| Seen { head, sought, ..seen(0., 10., None) });
            arranged(&pins, Some(EYE), 0.026, aim(500., None))[0].place
        };
        let none = (0., false);
        assert_eq!([place([none; 3]), place([none, none, (50., false)]), place([none, (50., false), (50., true)])], [0, 2, 2]);
    }

    #[test]
    fn the_last_that_parts_stands_for_the_rest_and_a_column_goes_up() {
        let pins: Vec<_> = (0..11).map(|_| seen(0., 10., None)).collect();
        let column = Aim { column: true, ..aim(500., None).unwrap() };
        let spots = arranged(&pins, Some(EYE), 0.026, Some(column));
        assert_eq!((spots.len(), spots[7].count, spots[7].shift), (8, 4, [0., -322.]));
        assert!(spots.iter().all(|spot| spot.parted && spot.place == 0));
    }

    #[test]
    fn one_way_parts_at_a_time_the_one_aimed_at_before() {
        let pins = [seen(0., 10., None), seen(0., 10., None), seen(0.4, 10., None), seen(0.4, 10., None)];
        let parted =
            |aim| arranged(&pins, Some(EYE), 0.026, aim).iter().filter(|spot| spot.parted).map(|spot| spot.pin).collect::<Vec<_>>();
        assert_eq!((parted(aim(515., None)), parted(aim(525., None))), (vec![0, 1], vec![2, 3]));
        assert_eq!(parted(aim(525., Some(1))), [0, 1]);
        let away = Aim { stays: true, ..aim(900., Some(1)).unwrap() };
        assert_eq!(parted(Some(away)), [0, 1], "the wheel holds its pin");
    }
}
