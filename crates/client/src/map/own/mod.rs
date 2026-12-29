//! What the user does so that a game has a map (`own-maps.json`). Maps they add: no picture and no pins but the user's, in
//! the coordinates of the game's camera, so one may be there before the game ever told them. A source's maps they tie to
//! the game by those coordinates (`bound`).

mod bound;

use std::sync::Arc;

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

use crate::{
    Registry,
    library::GameId,
    registry::Capabilities,
    storage::{Paths, Stored, random_hex},
};

const SOURCE: &str = "own";
/// Metres across the plane: twenty kilometres from where the user started is past most worlds' edge.
pub const ACROSS: f64 = 40_000.;
/// A tile's pixel is some 15 cm there, about as on the catalogs' maps.
const DEEPEST: u8 = 10;
const BACKGROUND: u32 = 0x0E1215;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct File {
    /// Oldest first, as their tabs go.
    maps: Vec<Own>,
    bound: Vec<Bound>,
}

#[derive(Serialize, Deserialize)]
struct Own {
    id: String,
    game: GameId,
    name: String,
    /// From the first time the camera was found on it, and never another: the pins lie by it.
    ground: Option<Ground>,
}

/// A `Frame` as kept.
#[derive(Clone, Copy, Serialize, Deserialize)]
struct Ground {
    axes: [usize; 3],
    origin: [f64; 2],
    scale: [f64; 2],
}

/// The game's axes along a plane seen from above, and up; whether the second runs up it.
fn from_above(camera: &Camera) -> ([usize; 3], bool) {
    let [x, y] = [[1, 2], [0, 2], [0, 1]][camera.up];
    // The plane's y grows down: right of a way is a turn from x to y there. Else the world would be mirrored.
    let turn = camera.forward[x] * camera.right[y] - camera.forward[y] * camera.right[x];
    ([x, y, camera.up], turn < 0.)
}

impl Ground {
    /// The camera's place in the middle.
    fn around(camera: &Camera) -> Self {
        let (at, (axes, mirrored)) = (camera.at.map(f64::from), from_above(camera));
        let ([x, y, _], across) = (axes, 1. / (ACROSS * f64::from(camera.metre())));
        let scale = [across, if mirrored { -across } else { across }];
        Self { axes, origin: [0.5 - at[x] * scale[0], 0.5 - at[y] * scale[1]], scale }
    }

    fn frame(self) -> Frame {
        let Self { axes, origin: [x, y], scale: [across, down] } = self;
        Frame::straight(axes, Point { x, y }, (across, down))
    }
}

impl Own {
    fn offer(&self) -> MapOffer {
        MapOffer {
            id: Ref::new(&source(), &self.id),
            name: self.name.clone(),
            thumbnail: None,
            revision: self.ground.map(|_| "begun".to_owned()),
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
        let own = Arc::new(Self(Mutex::new(Stored::load(paths.own_maps()))));
        registry.add(Capabilities { maps: Some(own.clone()), ..Capabilities::default() });
        own
    }

    pub fn holds(map: &Ref) -> bool {
        map.source().as_str() == SOURCE
    }

    pub fn of(&self, game: &GameId) -> Vec<MapOffer> {
        self.0.lock().maps.iter().filter(|own| own.game == *game).map(Own::offer).collect()
    }

    pub fn create(&self, game: &GameId, name: &str) -> Ref {
        let own = Own { id: random_hex::<8>(), game: game.clone(), name: name.to_owned(), ground: None };
        let id = own.offer().id;
        self.0.lock().edit(|file| file.maps.push(own));
        id
    }

    pub fn rename(&self, map: &Ref, name: &str) {
        self.edit(map, |own| own.name = name.to_owned());
    }

    pub fn delete(&self, map: &Ref) {
        if Self::holds(map) {
            self.0.lock().edit(|file| file.maps.retain(|own| own.id != map.id()));
        }
    }

    /// The map begins where the camera is; `false`: it had begun, and stays as it is.
    pub fn begin(&self, map: &Ref, camera: &Camera) -> bool {
        let waits = self.0.lock().maps.iter().any(|own| own.id == map.id() && own.ground.is_none());
        if waits {
            self.edit(map, |own| own.ground = Some(Ground::around(camera)));
        }
        waits
    }

    /// The maps of a game whose key moved go along; whether there were any.
    pub fn moved(&self, moved_to: impl Fn(&GameId) -> Option<GameId>) -> bool {
        let mut file = self.0.lock();
        let games = file.maps.iter().map(|own| &own.game).chain(file.bound.iter().map(|bound| &bound.game));
        let moves = GameId::moves(games, moved_to);
        if moves.is_empty() {
            return false;
        }
        file.edit(|file| {
            for game in file.maps.iter_mut().map(|own| &mut own.game).chain(file.bound.iter_mut().map(|bound| &mut bound.game)) {
                if let Some((_, to)) = moves.iter().find(|(from, _)| from == game) {
                    *game = to.clone();
                }
            }
        });
        true
    }

    fn edit(&self, map: &Ref, change: impl FnOnce(&mut Own)) {
        if Self::holds(map) {
            self.0.lock().edit(|file| {
                if let Some(own) = file.maps.iter_mut().find(|own| own.id == map.id()) {
                    change(own);
                }
            });
        }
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
        let map = self.0.lock().maps.iter().find(|own| own.id == offer.id.id()).map(Own::map);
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
        maps.rename(&id, "Cellar");
        let kept = OwnMaps::open(&paths, &registry);
        assert_eq!(kept.of(&moved).iter().map(|offer| (&offer.id, offer.name.as_str())).collect::<Vec<_>>(), [(&id, "Cellar")]);
        kept.delete(&id);
        assert!(kept.of(&moved).is_empty() && kept.of(&game).is_empty());
    }
}
