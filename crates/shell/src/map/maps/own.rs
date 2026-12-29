//! The user's own maps: made and named, begun where the game's camera is first found, deleted with all that is on them. And a
//! source's map they tie to the game.

use client::map::own::OwnMaps;
use gpui_kit::{App, Context, Task};
use i18n::Arg;
use model::{Camera, Places, Point, Ref};

use super::{Maps, MapsEvent};
use crate::ui::{key, text::tf};

impl Maps {
    /// One more for the open game; it opens.
    pub(in crate::map) fn create_own(&mut self, cx: &mut Context<Self>) {
        let Some(game) = self.game.clone() else { return };
        let number = self.own.of(&game).len() + 1;
        let id = self.own.create(&game, &tf(cx, key::MAP_OWN_NAME, &[("number", Arg::Num(number as f64))]));
        self.list(true, cx);
        if let Some(index) = self.offers.iter().position(|offer| offer.id == id) {
            self.pick(index, cx);
        }
    }

    /// The open map, when it is the user's.
    pub(in crate::map) fn chosen_own(&self) -> Option<&model::MapOffer> {
        self.offers.get(self.chosen).filter(|offer| OwnMaps::holds(&offer.id))
    }

    pub(in crate::map) fn rename_own(&mut self, map: &Ref, name: &str, cx: &mut Context<Self>) {
        self.own.rename(map, name);
        self.own_changed(cx);
    }

    pub(super) fn begin_own(&mut self, map: &Ref, camera: &Camera, cx: &mut Context<Self>) {
        if self.own.begin(map, camera) {
            self.own_changed(cx);
        }
    }

    pub(super) fn move_own(&mut self, cx: &mut Context<Self>) {
        let list = self.library.read(cx).scanned();
        if list.is_some_and(|list| self.own.moved(|game| list.moved_to(game).cloned())) {
            self.own_changed(cx);
        }
    }

    /// Both boards let go of the map before its data goes.
    pub(in crate::map) fn delete_own(&mut self, map: &Ref, cx: &mut Context<Self>) {
        if self.tracking().is_some_and(|spot| spot.map == *map) {
            self.stop_tracking(cx);
        }
        self.own.delete(map);
        self.own_changed(cx);
        if self.board.read(cx).id() == Some(map) {
            self._load = Task::ready(());
        }
        for board in [self.board.clone(), self.live_map.read(cx).board.clone()] {
            if board.read(cx).id() == Some(map) {
                board.update(cx, |board, _| board.forget());
            }
        }
        self.erase(map.clone(), cx).detach();
    }

    /// The user goes to say where on the open map they stand.
    pub(in crate::map) fn tie(&mut self, cx: &mut Context<Self>) {
        if let (Some(game), Some(offer)) = (&self.game, self.offers.get(self.chosen)) {
            self.own.bind(game, offer);
            self.retie(cx);
        }
    }

    /// The open map is as its source has it again.
    pub(in crate::map) fn untie(&mut self, cx: &mut Context<Self>) {
        if let Some(map) = self.board.read(cx).id() {
            self.own.unbind(map);
            self.retie(cx);
        }
    }

    /// Of the open map, while it is tied by them: its source may tie it by now.
    pub(in crate::map) fn places_told(&self, cx: &App) -> Option<usize> {
        let board = self.board.read(cx);
        board.map.ready().filter(|map| map.places == Places::Camera)?;
        Some(self.own.tied(board.id()?)?.told)
    }

    pub(super) fn stood(&mut self, map: &Ref, camera: &Camera, at: Point, cx: &mut Context<Self>) {
        self.own.tell(map, camera, at);
        self.retie(cx);
        if self.board.read(cx).map.ready().is_some_and(|map| map.frame.is_some()) {
            cx.emit(MapsEvent::Tied);
        }
    }

    fn retie(&mut self, cx: &mut Context<Self>) {
        let tied = self.board.read(cx).id().and_then(|map| self.own.tied(map));
        let (places, frame) = tied.map_or((Places::Trainer, None), |tied| (tied.places, tied.frame));
        self.board.update(cx, |board, cx| board.retie(places, frame, cx));
        self.follow_minimap(cx);
        cx.notify();
    }

    fn own_changed(&mut self, cx: &mut Context<Self>) {
        self.list(true, cx);
        self.follow_minimap(cx);
    }
}
