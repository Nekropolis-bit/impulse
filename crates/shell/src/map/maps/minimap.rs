//! The live map's side of `Maps`: whether anything shows it, the live run it follows, the minimap's zoom.

use client::library::GameId;
use gpui_kit::{App, Context};
use model::MapOffer;

use super::{LiveRun, Maps, put_first};

impl Maps {
    /// The live map follows the live run while the minimap, the nearby toast or the tracking strip is wanted, or its pins
    /// stand in the game (`set_standing`).
    pub fn set_wanted(&mut self, minimap: bool, nearby: bool, tracking: bool, cx: &mut Context<Self>) {
        self.docked = minimap || nearby || tracking;
        self.live_map.update(cx, |live, cx| live.set_nearby(nearby, cx));
        self.follow_minimap(cx);
    }

    /// `game` has maps that may place its player: its record's, or those the user made or tied to it.
    pub fn minimapped(&self, game: &GameId, cx: &App) -> bool {
        self.library.read(cx).game(game).is_some_and(|game| !game.maps().is_empty()) || !self.placed_by_user(game).is_empty()
    }

    /// Those tied first: a map of the user's own always finds the player. In the revision known last.
    fn placed_by_user(&self, game: &GameId) -> Vec<MapOffer> {
        let listed = |bound: MapOffer| self.offers.iter().find(|offer| offer.id == bound.id).cloned().unwrap_or(bound);
        self.own.bound_of(game).into_iter().map(listed).chain(self.own.of(game)).collect()
    }

    /// Whether its pins stand in the game's own world.
    pub fn set_standing(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.standing != on {
            self.standing = on;
            self.follow_minimap(cx);
        }
    }

    /// The minimap's zoom: closer for more `levels`, further for fewer. With no live map there is nothing to zoom.
    pub fn zoom_minimap(&self, levels: f64, cx: &mut Context<Self>) {
        if self.live_map.read(cx).ready(cx) {
            self.live_map.update(cx, |live, cx| live.zoom_by(levels, cx));
        }
    }

    /// The game's own maps need the player's place in the trainer's coordinates, the user's nothing.
    pub(super) fn follow_minimap(&mut self, cx: &mut Context<Self>) {
        let live = self.runs.read(cx).live_run().filter(|_| self.docked || self.standing);
        let run = live.and_then(|(game, run)| {
            let mut offers = if run.located().is_some() { self.library.read(cx).game(game)?.maps().to_vec() } else { Vec::new() };
            offers.extend(self.placed_by_user(game));
            put_first(&mut offers, self.trainers.read(cx).game_profile(game).map().as_ref());
            (!offers.is_empty()).then(|| LiveRun { game: game.clone(), offers, run })
        });
        self.live_map.update(cx, |live, cx| live.set_run(run, cx));
    }
}
