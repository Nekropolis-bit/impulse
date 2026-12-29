//! What the user does so that a game has a map (`own-maps.json`). Maps they add: no picture and no pins but the user's, in
//! the coordinates of the game's camera, so one may be there before the game ever told them. A source's maps they tie to
//! the game by those coordinates (`bound`).

mod bound;
mod wire;

use std::{mem, sync::Arc};

use futures::{
    StreamExt,
    stream::{self, BoxStream},
};
use model::{
    Camera, Failure, FailureKind, Frame, Locale, Map, MapOffer, Maps, Places, Point, Ref, Snapshot, Source, SourceId, Text, TileSet, Tiles,
};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use bound::Bound;
pub use bound::Tied;
pub use wire::{VERSION as WIRE, readable};

use crate::{
    Registry,
    library::GameId,
    map::state::{delete, live, merge_records, record, stamp, tombstone, touch},
    registry::Capabilities,
    storage::{Paths, Stored, now, random_hex},
};

const SOURCE: &str = "own";
/// Metres across the plane: twenty kilometres from where the user started is past most worlds' edge.
pub const ACROSS: f64 = 40_000.;
/// A tile's pixel is some 15 cm there, about as on the catalogs' maps.
const DEEPEST: u8 = 10;
const BACKGROUND: u32 = 0x0E1215;

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct File {
    /// Oldest first, as their tabs go.
    maps: Vec<Own>,
    bound: Vec<Bound>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Own {
    id: String,
    game: GameId,
    name: String,
    /// From the first time the camera was found on it, and never another: the pins lie by it.
    ground: Option<Ground>,
    #[serde(default)]
    updated: u64,
    #[serde(default)]
    deleted: bool,
}

record!(Own, Bound);

/// A `Frame` as kept.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Ground {
    axes: [usize; 3],
    origin: [f64; 2],
    scale: [f64; 2],
    /// When: of two the earlier stands.
    #[serde(default)]
    begun: u64,
}

impl File {
    /// Coordinates a damaged file or another PC may give are dropped, and ties older builds kept get their ids.
    fn mend(&mut self) {
        for own in &mut self.maps {
            own.ground = own.ground.filter(Ground::is_sound);
        }
        let mut bound = mem::take(&mut self.bound);
        // One deleted stays so whatever it holds, or another PC's copy would bring it back.
        bound.retain(|bound| bound.deleted || bound.is_sound());
        bound.iter_mut().for_each(Bound::name_itself);
        merge_records(&mut self.bound, &bound);
    }
}

/// The game's axes along a plane seen from above, and up; whether the second runs up it.
fn from_above(camera: &Camera) -> ([usize; 3], bool) {
    let [x, y] = [[1, 2], [0, 2], [0, 1]][camera.up];
    // The plane's y grows down: right of a way is a turn from x to y there. Else the world would be mirrored.
    let turn = camera.forward[x] * camera.right[y] - camera.forward[y] * camera.right[x];
    ([x, y, camera.up], turn < 0.)
}

impl Ground {
    fn is_sound(&self) -> bool {
        Frame::are_axes(self.axes) && self.origin.iter().all(|at| at.is_finite()) && self.scale.iter().all(|scale| scale.is_normal())
    }

    /// The camera's place in the middle.
    fn around(camera: &Camera) -> Self {
        let (at, (axes, mirrored)) = (camera.at.map(f64::from), from_above(camera));
        let ([x, y, _], across) = (axes, 1. / (ACROSS * f64::from(camera.metre())));
        let scale = [across, if mirrored { -across } else { across }];
        Self { axes, origin: [0.5 - at[x] * scale[0], 0.5 - at[y] * scale[1]], scale, begun: now() }
    }

    fn frame(self) -> Frame {
        let Self { axes, origin: [x, y], scale: [across, down], .. } = self;
        Frame::straight(axes, Point { x, y }, (across, down))
    }
}

impl Own {
    fn offer(&self) -> MapOffer {
        MapOffer {
            id: Ref::new(&source(), &self.id),
            name: self.name.clone(),
            thumbnail: None,
            revision: self.ground.map(|ground| format!("begun-{}", ground.begun)),
        }
    }

    fn map(&self) -> Map {
        let tiles = Tiles { template: None, flipped: false, size: 256, min_zoom: 0, max_zoom: DEEPEST, bounds: None };
        Map {
            tile_sets: vec![TileSet { id: SOURCE.into(), name: Text::Plain(String::new()), tiles }],
            background: BACKGROUND,
            categories: Vec::new(),
            pins: Vec::new(),
            regions: Vec::new(),
            labels: Vec::new(),
            places: Places::Camera,
            frame: self.ground.map(Ground::frame),
            teleport: false,
            unfinished: false,
        }
    }
}

fn source() -> SourceId {
    SourceId::new(SOURCE).expect("a valid source id")
}

/// Each change is saved at once (blocking: a tiny file).
pub struct OwnMaps(Mutex<Stored<File>>);

impl OwnMaps {
    /// Their maps open through `registry` from now on.
    pub fn open(paths: &Paths, registry: &Registry) -> Arc<Self> {
        let mut kept = Stored::<File>::load(paths.own_maps());
        let mut file = File::clone(&kept);
        file.mend();
        if file != *kept {
            *kept.get_mut() = file;
        }
        let own = Arc::new(Self(Mutex::new(kept)));
        registry.add(Capabilities { maps: Some(own.clone()), ..Capabilities::default() });
        own
    }

    pub fn holds(map: &Ref) -> bool {
        map.source().as_str() == SOURCE
    }

    /// Whether `map` is one of them, not deleted.
    pub fn has(&self, map: &Ref) -> bool {
        Self::holds(map) && live(&self.0.lock().maps).any(|own| own.id == map.id())
    }

    pub fn of(&self, game: &GameId) -> Vec<MapOffer> {
        live(&self.0.lock().maps).filter(|own| own.game.same_anywhere(game)).map(Own::offer).collect()
    }

    pub fn create(&self, game: &GameId, name: &str) -> Ref {
        let own = Own { id: random_hex::<8>(), game: game.clone(), name: name.to_owned(), ground: None, updated: stamp(0), deleted: false };
        let id = own.offer().id;
        self.0.lock().edit(|file| file.maps.push(own));
        id
    }

    /// Whether it had another name: the same one again would go over a rename on another PC.
    pub fn rename(&self, map: &Ref, name: &str) -> bool {
        let mut file = self.0.lock();
        let other = Self::holds(map) && live(&file.maps).any(|own| own.id == map.id() && own.name != name);
        if other {
            file.edit(|file| touch(&mut file.maps, map.id(), |own| own.name = name.to_owned()));
        }
        other
    }

    pub fn delete(&self, map: &Ref) {
        if Self::holds(map) {
            self.0.lock().edit(|file| delete(&mut file.maps, map.id()));
        }
    }

    /// The map begins where the camera is; `false`: it had begun, and stays as it is.
    pub fn begin(&self, map: &Ref, camera: &Camera) -> bool {
        let mut kept = self.0.lock();
        let Some(at) = kept.maps.iter().position(|own| own.id == map.id() && !own.deleted && own.ground.is_none()) else { return false };
        // No stamp: it merges by itself, and must not undo a rename on another PC.
        kept.edit(|file| file.maps[at].ground = Some(Ground::around(camera)));
        true
    }

    /// The maps of a game whose key moved go along; whether there were any.
    pub fn moved(&self, moved_to: impl Fn(&GameId) -> Option<GameId>) -> bool {
        let mut file = self.0.lock();
        let games = live(&file.maps).map(|own| &own.game).chain(live(&file.bound).map(|bound| &bound.game));
        // Another folder is the same game here.
        let moves = GameId::moves(games, |game| moved_to(game).filter(|to| !to.same_anywhere(game)));
        if moves.is_empty() {
            return false;
        }
        file.edit(|file| {
            let to = |game: &GameId| moves.iter().find(|(from, _)| from == game).map(|(_, to)| to.clone());
            for own in &mut file.maps {
                if let Some(to) = to(&own.game) {
                    (own.game, own.updated) = (to, stamp(own.updated));
                }
            }
            // A tie's id is of its game: the old one goes on every PC, the new one keeps its stamp and may lose to a later.
            let ties = file.bound.iter_mut().filter(|bound| !bound.deleted).filter_map(|bound| {
                let moved = bound.moved(to(&bound.game)?);
                tombstone(bound);
                Some(moved)
            });
            let ties: Vec<_> = ties.collect();
            file.bound.extend(ties);
            file.mend();
        });
        true
    }
}

impl Source for OwnMaps {
    fn id(&self) -> SourceId {
        source()
    }

    fn bundled(&self) -> bool {
        true
    }
}

impl Maps for OwnMaps {
    fn map(&self, offer: &MapOffer, _: &Locale) -> BoxStream<'static, Snapshot<Map>> {
        let map = live(&self.0.lock().maps).find(|own| own.id == offer.id.id()).map(Own::map);
        stream::iter([Snapshot::Fresh(map.ok_or_else(|| Failure::new(FailureKind::NotFound)))]).boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::temp_paths;

    /// Unreal's axes: x ahead, y to the right, z up; `mirrored`: y to the left.
    fn camera(near: f32, mirrored: bool) -> Camera {
        let right = if mirrored { -1. } else { 1. };
        Camera { at: [300., -200., 50.], forward: [0.8, 0., -0.6], right: [0., right, 0.], up: 2, near }
    }

    #[test]
    fn a_map_begins_around_the_camera_and_is_no_mirror_image() {
        for (near, metre) in [(0.05, 1.), (10., 100.)] {
            for mirrored in [false, true] {
                let camera = camera(near, mirrored);
                let frame = Ground::around(&camera).frame();
                let at = camera.at.map(f64::from);
                let middle = frame.to_map(at);
                assert!((middle.x - 0.5).abs() < 1e-9 && (middle.y - 0.5).abs() < 1e-9, "{middle:?}");
                assert_eq!((frame.metre, frame.height(at)), (metre, 50.));
                let [ahead, right] = [camera.forward, camera.right].map(|way| frame.bearing(way.map(f64::from)).unwrap());
                assert!(((right - ahead).sin() - 1.).abs() < 1e-6, "right is a quarter clockwise of ahead");
            }
        }
    }

    #[test]
    fn a_map_is_there_the_next_time_and_begins_once() {
        let (paths, registry) = (temp_paths(), Registry::default());
        let game = GameId::exe("C:\\game.exe".as_ref());
        let maps = OwnMaps::open(&paths, &registry);
        let id = maps.create(&game, "Cave");
        let revision = || OwnMaps::open(&paths, &registry).of(&game).remove(0).revision;
        let empty = revision();
        assert!(maps.begin(&id, &camera(10., false)));
        assert_ne!(empty, revision());
        assert!(!maps.begin(&id, &camera(0.05, true)));
        let frame = OwnMaps::open(&paths, &registry).0.lock().maps[0].map().frame;
        assert_eq!(frame, Some(Ground::around(&camera(10., false)).frame()));

        let moved = GameId::parse("store:steam:1@c:\\g").unwrap();
        assert!(maps.moved(|from| (*from == game).then(|| moved.clone())) && !maps.moved(|_| None));
        assert!(maps.rename(&id, "Cellar") && !maps.rename(&id, "Cellar"));
        let kept = OwnMaps::open(&paths, &registry);
        assert_eq!(kept.of(&moved).iter().map(|offer| (&offer.id, offer.name.as_str())).collect::<Vec<_>>(), [(&id, "Cellar")]);
        kept.delete(&id);
        assert!(kept.of(&moved).is_empty() && kept.of(&game).is_empty());
    }
}
