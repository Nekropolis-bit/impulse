//! The live map's side of `Maps`: whether anything shows it, the live run it follows, the minimap's zoom.

use client::library::GameId;
use gpui_kit::{App, Context};

use super::{LiveRun, Maps, put_first};

impl Maps {
    /// The live map follows the live run while the minimap, the nearby toast or the tracking strip is wanted, or its pins
    /// stand in the game (`set_standing`).
    pub fn set_wanted(&mut self, minimap: bool, nearby: bool, tracking: bool, cx: &mut Context<Self>) {
        self.docked = minimap || nearby || tracking;
        self.live_map.update(cx, |live, cx| live.set_nearby(nearby, cx));
        self.follow_minimap(cx);
    }

    /// `game` has maps that may place its player: its record's or the user's own, as a discovered one has no `Frame`.
    pub fn minimapped(&self, game: &GameId, cx: &App) -> bool {
        self.library.read(cx).game(game).is_some_and(|game| !game.maps().is_empty()) || !self.own.of(game).is_empty()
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

    /// The game's own maps need a trainer that places the player, the user's nothing.
    pub(super) fn follow_minimap(&mut self, cx: &mut Context<Self>) {
        let live = self.runs.read(cx).live_run().filter(|_| self.docked || self.standing);
        let run = live.and_then(|(game, run)| {
            let located = run.trainer.as_ref().is_some_and(|trainer| trainer.tracker.is_some());
            let mut offers = if located { self.library.read(cx).game(game)?.maps().to_vec() } else { Vec::new() };
            offers.extend(self.own.of(game));
            put_first(&mut offers, self.trainers.read(cx).game_profile(game).map().as_ref());
            (!offers.is_empty()).then_some(LiveRun { offers, run })
        });
        self.live_map.update(cx, |live, cx| live.set_run(run, cx));
    }
}
