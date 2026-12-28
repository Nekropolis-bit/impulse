//! The user's own maps: made and named, begun where the game's camera is first found, deleted with all that is on them.

use client::map::own::OwnMaps;
use gpui_kit::{Context, Task};
use i18n::Arg;
use model::{Camera, Ref};

use super::Maps;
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

    fn own_changed(&mut self, cx: &mut Context<Self>) {
        self.list(true, cx);
        self.follow_minimap(cx);
    }
}
