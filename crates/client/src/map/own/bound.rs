//! A source's map that nothing ties to the game, tied by the user: at some of its places they say that they stand there.

use std::sync::Arc;

use futures::{StreamExt, stream::BoxStream};
use model::{Camera, Frame, Locale, Map, MapOffer, Places, Point, Ref, Snapshot};
use serde::{Deserialize, Serialize};

use super::{File, OwnMaps, from_above};
use crate::{
    Registry,
    library::GameId,
    map::state::{delete, live, stamp, touch},
};

/// Metres along the ground: a place told this near to another is that one told anew. A frame by nearer ones would be a guess.
const APART: f64 = 60.;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Bound {
    /// Of its map and game, the same on every PC: `name_itself`.
    #[serde(skip)]
    pub id: String,
    map: String,
    pub game: GameId,
    name: String,
    revision: Option<String>,
    axes: [usize; 3],
    mirrored: bool,
    metre: f64,
    places: Vec<([f64; 3], [f64; 2])>,
    #[serde(default)]
    pub updated: u64,
    #[serde(default)]
    pub deleted: bool,
}

fn id(map: &str, game: &GameId) -> String {
    let (game, member) = game.anywhere();
    format!("{map} {game}|{member}")
}

impl Bound {
    pub fn name_itself(&mut self) {
        self.id = id(&self.map, &self.game);
    }

    pub fn moved(&self, game: GameId) -> Self {
        Self { game, ..self.clone() }
    }

    pub fn is_sound(&self) -> bool {
        let finite = |(position, at): &([f64; 3], [f64; 2])| position.iter().chain(at).all(|at| at.is_finite());
        Frame::are_axes(self.axes) && self.metre.is_finite() && self.metre > 0. && self.places.iter().all(finite)
    }

    fn tell(&mut self, camera: &Camera, at: Point) {
        (self.axes, self.mirrored) = from_above(camera);
        self.metre = camera.metre().into();
        let ([x, y, _], here) = (self.axes, camera.at.map(f64::from));
        let near = APART * self.metre;
        // Nor are two places drawn at one point.
        self.places.retain(|(told, drawn)| (told[x] - here[x]).hypot(told[y] - here[y]) >= near && *drawn != [at.x, at.y]);
        self.places.push((here, [at.x, at.y]));
    }

    /// Two places tell it, more tell it better.
    fn frame(&self) -> Option<Frame> {
        let places: Vec<_> = self.places.iter().map(|&(position, [x, y])| (position, Point { x, y })).collect();
        let frame = (places.len() > 1).then(|| Frame::laid(self.axes, self.mirrored, &places)).flatten()?;
        Some(Frame { metre: self.metre, ..frame })
    }
}

fn placed(file: &File, game: &GameId) -> impl Iterator<Item = MapOffer> {
    let offer = |bound: &Bound| {
        let Bound { name, revision, .. } = bound;
        Some(MapOffer { id: Ref::parse(&bound.map)?, name: name.clone(), thumbnail: None, revision: revision.clone() })
    };
    live(&file.bound).filter(move |bound| bound.game.same_anywhere(game) && bound.frame().is_some()).filter_map(offer)
}

/// How a map is tied to the game.
#[derive(Clone, Debug, PartialEq)]
pub struct Tied {
    pub places: Places,
    pub frame: Option<Frame>,
    /// How many places the user told.
    pub told: usize,
}

impl OwnMaps {
    /// How the user tied `map` to `game`: another may use the same one. `None`: as its source ties it.
    pub fn tied(&self, game: &GameId, map: &Ref) -> Option<Tied> {
        let (file, id) = (self.0.lock(), id(&map.to_string(), game));
        let bound = live(&file.bound).find(|bound| bound.id == id)?;
        Some(Tied { places: Places::Camera, frame: bound.frame(), told: bound.places.len() })
    }

    /// Whether `of` or `bound_of` has any.
    pub fn any_of(&self, game: &GameId) -> bool {
        let file = self.0.lock();
        live(&file.maps).any(|own| own.game.same_anywhere(game)) || placed(&file, game).next().is_some()
    }

    /// Those of `game` that place the player.
    pub fn bound_of(&self, game: &GameId) -> Vec<MapOffer> {
        placed(&self.0.lock(), game).collect()
    }

    /// The user goes to tell its places.
    pub fn bind(&self, game: &GameId, offer: &MapOffer) {
        let MapOffer { id, name, revision, .. } = offer.clone();
        let map = id.to_string();
        let mut bound = Bound {
            id: self::id(&map, game),
            map,
            game: game.clone(),
            name,
            revision,
            axes: [0, 1, 2],
            mirrored: false,
            metre: 1.,
            places: Vec::new(),
            updated: stamp(0),
            deleted: false,
        };
        self.0.lock().edit(|file| match file.bound.iter_mut().find(|had| had.id == bound.id) {
            Some(had) => {
                bound.updated = stamp(had.updated);
                *had = bound;
            }
            None => file.bound.push(bound),
        });
    }

    /// The player, where the camera is, stands `at` this point of the picture.
    pub fn tell(&self, game: &GameId, map: &Ref, camera: &Camera, at: Point) {
        self.0.lock().edit(|file| touch(&mut file.bound, &id(&map.to_string(), game), |bound| bound.tell(camera, at)));
    }

    pub fn unbind(&self, game: &GameId, map: &Ref) {
        self.0.lock().edit(|file| delete(&mut file.bound, &id(&map.to_string(), game)));
    }

    /// `offer`'s map from its source, tied as the user has it for `game`.
    pub fn load(
        self: &Arc<Self>,
        registry: &Registry,
        game: Option<&GameId>,
        offer: &MapOffer,
        locale: &Locale,
    ) -> BoxStream<'static, Snapshot<Map>> {
        let (own, game, id) = (self.clone(), game.cloned(), offer.id.clone());
        let tie = move |map: Map| match game.as_ref().and_then(|game| own.tied(game, &id)) {
            Some(Tied { places, frame, .. }) if map.untied() => Map { places, frame, ..map },
            _ => map,
        };
        let snapshots = registry.map(offer, locale).map(move |snapshot| match snapshot {
            Snapshot::Cached(map) => Snapshot::Cached(map.map(&tie)),
            Snapshot::Fresh(map) => Snapshot::Fresh(map.map(&tie)),
        });
        snapshots.boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::temp_paths;

    fn camera(at: [f32; 3], near: f32) -> Camera {
        Camera { at, forward: [1., 0., 0.], right: [0., 1., 0.], up: 2, near }
    }

    #[test]
    fn two_places_tie_a_map_and_a_third_mends_it() {
        let (paths, registry) = (temp_paths(), Registry::default());
        let game = GameId::exe("C:\\game.exe".as_ref());
        let offer = MapOffer { id: Ref::parse("wiki:bay").unwrap(), name: "Bay".into(), thumbnail: None, revision: Some("r1".into()) };
        let maps = OwnMaps::open(&paths, &registry);
        assert_eq!(maps.tied(&game, &offer.id), None);
        maps.bind(&game, &offer);
        // A centimetre is a hundred thousandth of the picture, which lies as the ground does: x ahead, y to the right.
        let point = |x: f32, y: f32| Point { x: f64::from(y) / 1e5, y: 1. - f64::from(x) / 1e5 };
        let tell = |x: f32, y: f32| maps.tell(&game, &offer.id, &camera([x, y, 70.], 10.), point(x, y));
        let told = || maps.tied(&game, &offer.id).map(|tied| (tied.told, tied.frame.is_some()));
        tell(10_000., 20_000.);
        tell(13_000., 20_000.);
        assert_eq!((told(), maps.bound_of(&game)), (Some((1, false)), Vec::new()), "thirty metres on is the same place");
        assert!(!maps.any_of(&game));
        tell(50_000., 40_000.);
        assert_eq!((told(), maps.bound_of(&game)), (Some((2, true)), vec![offer.clone()]));
        assert!(maps.any_of(&game));
        let kept = OwnMaps::open(&paths, &registry);
        let off = || {
            let (at, drawn) = (kept.tied(&game, &offer.id).unwrap().frame.unwrap().to_map([90_000., 5_000., 0.]), point(90_000., 5_000.));
            (at.x - drawn.x).hypot(at.y - drawn.y)
        };
        assert!(off() < 1e-9);
        assert_eq!(kept.tied(&game, &offer.id).unwrap().frame.map(|frame| (frame.metre, frame.axes[2])), Some((100., 2)));
        kept.tell(&game, &offer.id, &camera([90_000., 5_000., 70.], 10.), point(90_000., 6_000.));
        assert!((1e-3..1e-2).contains(&off()), "part of the way to where it was told: {}", off());

        let moved = GameId::parse("store:steam:1@c:\\g").unwrap();
        assert!(kept.moved(|from| (*from == game).then(|| moved.clone())));
        assert_eq!(kept.bound_of(&moved), std::slice::from_ref(&offer));
        kept.unbind(&moved, &offer.id);
        assert_eq!(kept.tied(&moved, &offer.id), None);
    }

    #[test]
    fn two_games_tie_one_map_each_for_itself() {
        let (paths, registry) = (temp_paths(), Registry::default());
        let [a, b] = ["wand:1", "wand:2"].map(|game| GameId::parse(game).unwrap());
        let offer = MapOffer { id: Ref::parse("wiki:bay").unwrap(), name: "Bay".into(), thumbnail: None, revision: None };
        let maps = OwnMaps::open(&paths, &registry);
        for (game, far) in [(&a, 20_000.), (&b, 90_000.)] {
            maps.bind(game, &offer);
            maps.tell(game, &offer.id, &camera([0.; 3], 10.), Point { x: 0.1, y: 0.1 });
            maps.tell(game, &offer.id, &camera([far, 0., 0.], 10.), Point { x: 0.6, y: 0.1 });
        }
        let kept = maps.tied(&a, &offer.id);
        assert!(kept.as_ref().is_some_and(|tied| tied.frame.is_some()) && kept != maps.tied(&b, &offer.id));
        assert_eq!(maps.bound_of(&b), std::slice::from_ref(&offer));
        maps.tell(&b, &offer.id, &camera([0., 70_000., 0.], 10.), Point { x: 0.1, y: 0.9 });
        maps.unbind(&b, &offer.id);
        assert_eq!((maps.tied(&a, &offer.id), maps.tied(&b, &offer.id)), (kept, None));
    }
}
