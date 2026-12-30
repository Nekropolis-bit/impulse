//! The live map's pins as they stand in the game's own world: which ones, where, and what they show.

use std::rc::Rc;

use client::map::{
    route,
    state::Face,
    world::{Around, Settings, closest},
};
use gpui_kit::{App, Entity, SharedString};
use model::{Frame, Map, Places, Ref};

use super::{LiveMap, nearby::group_name};
use crate::{
    map::{
        board::{Place, plane},
        markers::{GroupIcon, Look, Marker, appearance},
    },
    run::{Fix, Tracker},
};

pub struct Standing {
    pub place: Place,
    pub teleport: bool,
    pub name: SharedString,
    /// In the coordinates of the map's places; at the player's height when the map does not tell its own.
    pub at: [f64; 3],
    /// The map does not.
    pub level: bool,
    /// Along the ground, in metres.
    pub distance: f64,
    pub marker: Marker,
    pub face: Option<Face>,
}

impl Standing {
    pub fn tracked(&self) -> bool {
        self.marker.look == Look::Selected
    }
}

/// What a pin put in the game goes on.
#[derive(Clone, PartialEq)]
pub struct Ground {
    pub map: Ref,
    pub places: Places,
    pub frame: Frame,
}

/// By the radius and how many, whether pins with no height stand, and the tracked one.
pub(super) type Stood = Around<(u16, u8, bool, Option<Place>), Place>;

impl LiveMap {
    /// The map whose pins stand in the game now.
    pub fn ground(&self, cx: &App) -> Option<Ground> {
        let board = self.board.read(cx);
        let map = board.map.ready()?;
        Some(Ground { map: board.id()?.clone(), places: map.places, frame: map.frame.clone()? })
    }

    /// How the map lies in the game, once that is known, and who tells where the player is on it.
    pub fn placing<'a>(&self, cx: &'a App) -> Option<(Option<&'a Frame>, &'a Entity<Tracker>)> {
        let board = self.board.read(cx);
        let map = board.map.ready().filter(|map| map.finds_player())?;
        Some((map.frame.as_ref(), board.tracker()?))
    }

    /// The map's copy: the icons of a fresher one may be others.
    pub fn copy<'a>(&self, cx: &'a App) -> Option<&'a Rc<Map>> {
        self.board.read(cx).map.ready()
    }

    pub fn icon<'a>(&'a self, face: Option<&'a Face>, cx: &'a App) -> GroupIcon<'a> {
        self.board.read(cx).icon(face, cx)
    }

    pub fn group(&self, place: &Place, cx: &App) -> Option<SharedString> {
        let board = self.board.read(cx);
        group_name(board, board.map.ready()?, place)
    }

    /// The tracked pin wherever it is and those the map shows around the `player`, nearest first.
    pub fn standing(&self, player: Fix, settings: Settings, draft: Option<(&Place, [f64; 3])>, cx: &App) -> Vec<Standing> {
        let board = self.board.read(cx);
        let Some((map, frame)) = board.map.ready().and_then(|map| Some((map, map.frame.as_ref()?))) else { return Vec::new() };
        let (listing, routed) = (board.listing(map), board.routed().map(|to| to.place));
        let marks = listing.marks();
        let (here, level) = (player.position, player.height && settings.heightless);
        let stands = |position: Option<[f64; 3]>| position.is_some() || level;
        let pins = map
            .pins
            .iter()
            .enumerate()
            .filter(|(_, pin)| stands(pin.position))
            .map(|(index, pin)| (frame.lies(pin.at, pin.position), Place::Map(index)));
        let mine = marks
            .order(None)
            .filter(|pin| stands(pin.position))
            .map(|pin| (frame.lies(plane(pin.at), pin.position), Place::Mine(pin.id.clone())));
        // `order` gives only those that show.
        let shows = |place: &Place| Some(place) != routed.as_ref() && !matches!(place, Place::Map(index) if !listing.shows(*index));
        let stand = |place: &Place| {
            let to = board.locate(place)?;
            let at = draft.map(|(_, at)| at).or(to.position).or_else(|| level.then(|| frame.to_game(to.at, frame.height(here))))?;
            let look = if Some(place) == routed.as_ref() { Look::Selected } else { Look::Plain };
            let (marker, face) = match place {
                Place::Map(index) => {
                    let (marker, face) = appearance(map, *index, to.found, look);
                    (Marker { level: None, ..marker }, face)
                }
                Place::Mine(id) => {
                    let (fill, face, found) = marks.appearance(board.saved.pin(id)?);
                    (Marker { fill, look, found, level: None }, face.cloned())
                }
            };
            Some(Standing {
                place: place.clone(),
                teleport: board.can_teleport_to(place),
                name: to.name.to_owned().into(),
                at,
                level: to.position.is_none(),
                distance: route::course(frame, here, true, to.at, Some(at)).distance,
                marker,
                face,
            })
        };
        if let Some((place, _)) = draft {
            return stand(place).into_iter().collect();
        }
        let (at, by) = (frame.to_map(here), (settings.radius, settings.most, level, routed.clone()));
        let mut around = self.around.borrow_mut();
        let around = around.chosen(frame, at, by, || closest(frame, at, &settings, pins.chain(mine), shows));
        routed.iter().chain(around).filter_map(stand).collect()
    }
}
