//! The live map's pins as they stand in the game's own world: which ones, where, and their markers.

use std::{rc::Rc, sync::Arc};

use client::map::{
    route,
    world::{Settings, closest},
};
use gpui_kit::{App, Entity, RenderImage, SharedString};
use model::{Frame, Map};

use super::LiveMap;
use crate::{
    map::{
        board::{Place, plane},
        markers::{Images, Look, Marker, MarkerPalette, TIP, appearance},
    },
    run::{Fix, Tracker},
};

pub struct Standing {
    pub name: SharedString,
    /// In the coordinates of the map's places; at the player's height when the map does not tell its own.
    pub at: [f64; 3],
    /// Along the ground, in metres.
    pub distance: f64,
    pub marker: Arc<RenderImage>,
    /// The marker's pixel that is on the place.
    pub tip: (f64, f64),
}

impl LiveMap {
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

    /// The tracked pin wherever it is and those the map shows around the `player`, nearest first.
    pub fn standing(&self, player: Fix, settings: Settings, images: &mut Images, scale: f32, cx: &App) -> Vec<Standing> {
        let board = self.board.read(cx);
        let Some((map, frame)) = board.map.ready().and_then(|map| Some((map, map.frame.as_ref()?))) else { return Vec::new() };
        let (listing, marks, routed) = (board.listing(map), board.marks(map), board.routed().map(|to| to.place));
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
        let around = closest(frame.to_map(here), settings.reach(frame), settings.most.into(), pins.chain(mine), shows);
        let palette = MarkerPalette::of(cx);
        let stand = |place: &Place| {
            let to = board.locate(place)?;
            let at = to.position.or_else(|| level.then(|| frame.to_game(to.at, frame.height(here))))?;
            let look = if Some(place) == routed.as_ref() { Look::Selected } else { Look::Plain };
            let (marker, face) = match place {
                Place::Map(index) => appearance(map, *index, to.found, look),
                Place::Mine(id) => {
                    let (fill, face, found) = marks.appearance(board.saved.pin(id)?);
                    (Marker { fill, look, found, level: None }, face.cloned())
                }
            };
            Some(Standing {
                name: to.name.to_owned().into(),
                at,
                distance: route::course(frame, here, true, to.at, to.position).distance,
                marker: images.marker(marker, board.icon(face.as_ref(), cx), scale, palette, cx)?,
                tip: (TIP.0 * look.scale() * f64::from(scale), TIP.1 * look.scale() * f64::from(scale)),
            })
        };
        routed.iter().chain(&around).filter_map(stand).collect()
    }
}
