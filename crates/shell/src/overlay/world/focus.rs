//! The cone is tighter on entry. Keep the current pin through small changes of aim.

use client::{camera::Fit, map::Place};
use model::Projection;

use crate::map::Standing;

pub(super) fn camera_point(at: [f64; 3], fit: Option<&Fit>) -> [f32; 3] {
    fit.map_or_else(|| at.map(|v| v as f32), |fit| fit.to_camera(at))
}

pub(super) fn pick(
    pins: &[Standing],
    fit: Option<&Fit>,
    projection: Projection,
    aim: [u32; 2],
    height: u32,
    held: Option<&Place>,
) -> Option<usize> {
    let points = pins.iter().enumerate().filter_map(|(i, pin)| {
        let pixel = (projection.pixel)(camera_point(pin.at, fit))?;
        Some((i, pixel, held == Some(&pin.place)))
    });
    closest(points, aim, height, projection.focal)
}

fn closest(points: impl Iterator<Item = (usize, [f32; 2], bool)>, aim: [u32; 2], height: u32, focal: f32) -> Option<usize> {
    if !focal.is_finite() || focal <= 0. {
        return None;
    }
    let [x, y] = aim.map(|v| v as f32);
    let center = height as f32 / 2.;
    let pitch = (center - y).atan2(focal);
    let (sin, cos) = pitch.sin_cos();
    let mut best = None;
    let mut least = 1.65_f32.to_radians().tan();
    for (index, [px, py], held) in points {
        // Both the tip and the head should be easy to point at.
        let vertical = center - py + (py - y).clamp(0., 20. * (height as f32 / 1080.).max(1.));
        let depth = focal * cos + vertical * sin;
        if depth <= 0. {
            continue;
        }
        let tangent = (px - x).hypot(vertical * cos - focal * sin) / depth;
        if held && tangent < 2.6_f32.to_radians().tan() {
            return Some(index);
        }
        if tangent < least {
            best = Some(index);
            least = tangent;
        }
    }
    best
}

#[test]
fn raised_aim_and_sticky_neighbours_follow_the_lens() {
    let pick = |x, held, y| closest([(0, [x, 310.], held), (1, [501., 300.], false)].into_iter(), [500, y], 1000, 1000.);
    assert_eq!(pick(522., false, 300), Some(1));
    assert_eq!(pick(540., true, 300), Some(0));
    assert_eq!(pick(550., true, 300), Some(1));
    assert_eq!(pick(510., true, 500), None);
    assert_eq!(pick(f32::NAN, true, 300), Some(1));
    let zoom = |f| closest([(0, [550., 500.], false)].into_iter(), [500, 500], 1000, f);
    assert_eq!((zoom(1000.), zoom(2000.)), (None, Some(0)));
}
