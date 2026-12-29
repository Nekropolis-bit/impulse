//! The user's own maps: made and named, begun where the game's camera is first found, deleted with all that is on them. And a
//! source's map they tie to the game. Both go to their other PCs, and come from them.

use anyhow::Result;
use client::map::own::OwnMaps;
use gpui_kit::{App, Context, Entity, Task};
use i18n::{Arg, Key};
use model::{Camera, Places, Point, Ref};

use super::{Board, Maps, MapsEvent};
use crate::ui::{key, text::tf};

impl Maps {
    /// One more for the open game; it opens.
    pub(in crate::map) fn create_own(&mut self, cx: &mut Context<Self>) {
        let Some(game) = self.game.clone() else { return };
        let number = self.own.of(&game).len() + 1;
        let id = self.own.create(&game, &tf(cx, key::MAP_OWN_NAME, &[("number", Arg::Num(number as f64))]));
        self.own_edited(cx);
        if let Some(index) = self.offers.iter().position(|offer| offer.id == id) {
            self.pick(index, cx);
        }
    }

    /// The open map, when it is the user's.
    pub(in crate::map) fn chosen_own(&self) -> Option<&model::MapOffer> {
        self.offers.get(self.chosen).filter(|offer| OwnMaps::holds(&offer.id))
    }

    pub(in crate::map) fn rename_own(&mut self, map: &Ref, name: &str, cx: &mut Context<Self>) {
        if self.own.rename(map, name) {
            self.own_edited(cx);
        }
    }

    pub(super) fn begin_own(&mut self, map: &Ref, camera: &Camera, cx: &mut Context<Self>) {
        if self.own.begin(map, camera) {
            // A closed board takes no fresher copy: it loads one as it opens.
            if !self.data_wanted(cx) && self.board.read(cx).id() == Some(map) {
                self.board.update(cx, |board, _| board.forget());
            }
            self.own_edited(cx);
        }
    }

    pub(super) fn move_own(&mut self, cx: &mut Context<Self>) {
        let list = self.library.read(cx).scanned();
        if list.is_some_and(|list| self.own.moved(|game| list.moved_to(game).cloned())) {
            self.own_edited(cx);
        }
    }

    pub(in crate::map) fn delete_own(&mut self, map: &Ref, cx: &mut Context<Self>) {
        self.own.delete(map);
        self.let_go(map, cx);
        self.own_edited(cx);
        self.erase(map.clone(), cx).detach();
    }

    /// Merges the user's other PCs' `documents` and answers with this PC's.
    pub fn merge_own(&mut self, documents: &[Vec<u8>], cx: &mut Context<Self>) -> Result<Vec<u8>> {
        if self.own.merge(documents)? {
            let shown = self.boards(cx).map(|board| board.read(cx).id().cloned());
            for map in shown.into_iter().flatten().filter(OwnMaps::holds) {
                if !self.own.has(&map) {
                    self.let_go(&map, cx);
                }
            }
            self.list(true, cx);
            self.retie(cx);
        }
        Ok(self.own.document())
    }

    /// The user goes to say where on the open map they stand.
    pub(in crate::map) fn tie(&mut self, cx: &mut Context<Self>) {
        if let (Some(game), Some(offer)) = (&self.game, self.offers.get(self.chosen)) {
            self.own.bind(game, offer);
            self.tie_edited(cx);
        }
    }

    /// The open map is as its source has it again.
    pub(in crate::map) fn untie(&mut self, cx: &mut Context<Self>) {
        let board = self.board.read(cx);
        if let Some((game, map)) = board.game().zip(board.id()) {
            self.own.unbind(game, map);
            self.tie_edited(cx);
        }
    }

    /// Of the open map, while it is tied by them: its source may tie it by now.
    pub(in crate::map) fn places_told(&self, cx: &App) -> Option<usize> {
        let board = self.board.read(cx);
        board.map.ready().filter(|map| map.places == Places::Camera)?;
        Some(self.own.tied(board.game()?, board.id()?)?.told)
    }

    /// What the user does next to tie the open map to the game that runs, once the camera is found.
    pub fn tie_step(&self, cx: &App) -> Option<Key> {
        let board = self.board.read(cx);
        let told = self.places_told(cx).filter(|_| board.running() && board.awaits_camera())?;
        Some(if told == 1 { key::MAP_TIE_AGAIN } else { key::MAP_TIE_FIRST })
    }

    pub(super) fn stood(&mut self, map: &Ref, camera: &Camera, at: Point, cx: &mut Context<Self>) {
        let Some(game) = self.board.read(cx).game() else { return };
        self.own.tell(game, map, camera, at);
        self.tie_edited(cx);
        if self.board.read(cx).map.ready().is_some_and(|map| map.frame.is_some()) {
            cx.emit(MapsEvent::Tied);
        }
    }

    fn boards(&self, cx: &App) -> [Entity<Board>; 2] {
        [self.board.clone(), self.live_map.read(cx).board.clone()]
    }

    /// Both boards, before its data goes.
    fn let_go(&mut self, map: &Ref, cx: &mut Context<Self>) {
        if self.tracking().is_some_and(|spot| spot.map == *map) {
            self.stop_tracking(cx);
        }
        if self.board.read(cx).id() == Some(map) {
            self._load = Task::ready(());
        }
        let nearby = self.live_map.read(cx).nearby().clone();
        if nearby.read(cx).toast().is_some_and(|toast| toast.spot.map == *map) {
            nearby.update(cx, |nearby, cx| nearby.dismiss(cx));
        }
        for board in self.boards(cx) {
            if board.read(cx).id() == Some(map) {
                board.update(cx, |board, _| board.forget());
            }
        }
    }

    fn tie_edited(&mut self, cx: &mut Context<Self>) {
        cx.emit(MapsEvent::Edited);
        self.retie(cx);
    }

    /// The boards show their maps as the user ties them now; one its source ties stays as it is.
    fn retie(&mut self, cx: &mut Context<Self>) {
        for board in self.boards(cx) {
            let shown = board.read(cx);
            let (Some(map), Some(game), Some(copy)) = (shown.id(), shown.game(), shown.map.ready()) else { continue };
            if OwnMaps::holds(map) || copy.places != Places::Camera && !copy.untied() {
                continue;
            }
            let (places, frame) = self.own.tied(game, map).map_or((Places::Trainer, None), |tied| (tied.places, tied.frame));
            if (copy.places, &copy.frame) != (places, &frame) {
                board.update(cx, |board, cx| board.retie(places, frame, cx));
            }
        }
        self.follow_minimap(cx);
        cx.notify();
    }

    fn own_edited(&mut self, cx: &mut Context<Self>) {
        cx.emit(MapsEvent::Edited);
        self.list(true, cx);
        self.follow_minimap(cx);
    }
}
