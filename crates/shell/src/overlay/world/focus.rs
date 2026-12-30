//! The cone is tighter on entry, and the current pin seems nearer than it is: small changes of aim keep it.

/// Degrees: so near the aim a pin is taken, and so far from it let go.
const TAKEN: f32 = 1.65;
const LEFT: f32 = 2.6;

/// Of pins at `points` by their pixel, with whether the pin was picked before. `head`: how high theirs are.
pub(super) fn closest(
    points: impl Iterator<Item = (usize, [f32; 2], bool)>,
    aim: [u32; 2],
    height: u32,
    focal: f32,
    head: f32,
) -> Option<usize> {
    if !focal.is_finite() || focal <= 0. {
        return None;
    }
    let [x, y] = aim.map(|v| v as f32);
    let center = height as f32 / 2.;
    let pitch = (center - y).atan2(focal);
    let (sin, cos) = pitch.sin_cos();
    let mut best = None;
    let [taken, left] = [TAKEN, LEFT].map(|angle| angle.to_radians().tan());
    let mut least = taken;
    for (index, [px, py], held) in points {
        // Both the tip and the head should be easy to point at.
        let vertical = center - py + (py - y).clamp(0., head);
        let depth = focal * cos + vertical * sin;
        if depth <= 0. {
            continue;
        }
        let tangent = (px - x).hypot(vertical * cos - focal * sin) / depth * if held { taken / left } else { 1. };
        if tangent < least {
            best = Some(index);
            least = tangent;
        }
    }
    best
}

#[test]
fn raised_aim_and_sticky_neighbours_follow_the_lens() {
    let pick = |x, held, y| closest([(0, [x, 310.], held), (1, [501., 300.], false)].into_iter(), [500, y], 1000, 1000., 20.);
    assert_eq!(pick(522., false, 300), Some(1));
    assert_eq!(pick(500., true, 300), Some(0));
    assert_eq!(pick(540., true, 300), Some(1), "one right under the aim");
    assert_eq!(pick(550., true, 300), Some(1));
    assert_eq!(pick(510., true, 500), None);
    assert_eq!(pick(f32::NAN, true, 300), Some(1));
    let zoom = |f| closest([(0, [550., 500.], false)].into_iter(), [500, 500], 1000, f, 20.);
    assert_eq!((zoom(1000.), zoom(2000.)), (None, Some(0)));
}
