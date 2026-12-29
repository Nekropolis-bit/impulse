//! Actions on an occurrence in the current live copy. Only the big board writes.

use client::map::{Place, state::pack_of};
use gpui_kit::{App, Context};

use super::{super::board::Then, Maps, Tracked};

impl Maps {
    pub fn can_mark_live(&self, cx: &App) -> bool {
        self.live_map.read(cx).board.read(cx).id().and_then(|id| self.reach(id, false, cx)).is_some()
    }

    pub fn found_live(&mut self, place: &Place, cx: &mut Context<Self>) {
        let live = self.live_map.read(cx).board.read(cx);
        let (Some(id), Some(map)) = (live.id().cloned(), live.map.ready()) else { return };
        if live.locate(place).is_none_or(|pin| pin.found) {
            return;
        }
        let pin = place.pinned(map);
        if self.hold(&id, false, cx) {
            self.board.update(cx, |board, cx| board.then(&id, Then::Found(pin), cx));
        }
    }

    pub fn track_live(&mut self, place: &Place, cx: &mut Context<Self>) {
        let board = self.live_map.read(cx).board.read(cx);
        if board.routed().is_some_and(|pin| pin.place == *place) {
            self.stop_tracking(cx);
        } else if board.locate(place).is_some_and(|pin| !pin.found)
            && let Some(tracked) = Tracked::at(board, place)
        {
            self.track(tracked, cx);
        }
    }

    pub fn travel_live(&mut self, place: &Place, cx: &mut Context<Self>) {
        let board = self.live_map.read(cx).board.clone();
        board.update(cx, |board, cx| board.catch_up(cx));
        let board = board.read(cx);
        if board.can_teleport_to(place)
            && let Some(pin) = board.locate(place)
        {
            self.teleport_live(place.clone(), pin.name.to_owned().into(), cx);
        }
    }

    /// A closed board can still be holding another tab. Claim the live tab before editing.
    pub fn edit_live(&mut self, place: &Place, cx: &mut Context<Self>) -> bool {
        let Place::Mine(pin) = place else { return false };
        let Some(id) = self.live_map.read(cx).board.read(cx).id().cloned() else { return false };
        pack_of(pin).is_none() && self.hold(&id, false, cx)
    }

    pub fn finish_live(&mut self, place: &Place, position: Option<[f64; 3]>, cx: &mut Context<Self>) -> bool {
        let Place::Mine(pin) = place else { return false };
        let live = self.live_map.read(cx).board.read(cx);
        let (Some(id), Some(map)) = (live.id(), live.map.ready()) else { return false };
        let board = self.board.read(cx);
        if !board.ready_for(id) || !board.map.ready().is_some_and(|held| held.frame == map.frame) {
            return false;
        }
        let Some(target) = board.target(pin.clone()) else { return false };
        self.board.update(cx, |board, cx| match position {
            Some(at) => board.place_mark(&target, at, cx),
            None => board.delete_mark(pin, cx),
        });
        true
    }
}
