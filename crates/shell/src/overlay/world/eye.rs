//! The game's camera, which the overlay in the game looks for in its memory while someone goes by it (`MapRun::eye`,
//! `MapRun::fitted`): those trackers hear where it is, the trainer's which way it looks. Here is also learned where the
//! trainer's places lie in the camera's world.

use std::time::Duration;

use client::{
    camera::{Cameras, Fit, Fitting, Hang, Orbit},
    library::GameId,
    storage::Paths,
};
use futures::StreamExt;
use gpui_kit::{App, Context, Entity, EventEmitter, Subscription, Task};
use i18n::Key;
use model::{CanvasEvent, Sight};

use crate::{
    overlay::{
        Layer,
        cards::notes::Notes,
        in_game::{InGame, InGameEvent},
    },
    run::{GameEvent, MapRun, Runs, Tracked, Tracker},
    trainer::Trainers,
    ui::key,
};

/// The map eases its player's turns, for longer than this.
const EVERY: Duration = Duration::from_millis(50);
/// Metres: the camera told this much nearer or further hangs as it did.
const NUDGE: f32 = 0.25;

pub(in crate::overlay) enum EyeEvent {
    /// Another world: what was drawn in the one before is gone.
    Opened,
    /// This canvas draws no marks.
    Markless,
}

pub(in crate::overlay) struct Eye {
    in_game: Entity<InGame>,
    layer: Entity<Layer>,
    runs: Entity<Runs>,
    trainers: Entity<Trainers>,
    notes: Entity<Notes>,
    cameras: Cameras,
    seeing: Option<Seeing>,
    // This canvas opens no world.
    blind: bool,
    // The HUD is up.
    over: bool,
}

/// The live game's.
struct Seeing {
    game: GameId,
    run: MapRun,
    fit: Option<Fit>,
    fitting: Fitting,
    // Where the player is from the camera, and what tells it.
    hang: Option<Hang>,
    orbit: Orbit,
    search: Option<Search>,
    _trackers: Vec<Subscription>,
}

#[derive(Clone, Copy, PartialEq)]
enum Camera {
    Looked,
    Found,
    Unfound,
}

struct Search {
    camera: Camera,
    // The user was asked to look around for it.
    turning: bool,
    _sights: Task<()>,
    _looks: Task<()>,
}

impl EventEmitter<EyeEvent> for Eye {}

impl Seeing {
    /// Someone goes by the camera.
    fn wanted(&self, cx: &App) -> bool {
        self.run.eyes().any(|eye| eye.read(cx).wanted())
    }

    /// A map shows nobody until it is found, and says so: its user goes to look around.
    fn awaited(&self, cx: &App) -> bool {
        self.run.eyes().any(|eye| eye.read(cx).awaited())
    }

    /// The trainer, while someone goes by the places it tells.
    fn asked<'a>(&self, cx: &'a App) -> Option<&'a Tracker> {
        self.run.told().map(|tracker| tracker.read(cx)).filter(|tracker| tracker.wanted())
    }

    /// A trainer that is asked for the player tells of play: a menu has no camera to find, and the search would never end.
    fn plays(&self, cx: &App) -> bool {
        self.asked(cx).is_none_or(|tracker| tracker.last().is_some())
    }

    /// The trainer tells of no player; one only asked now, as for another map's tab, has not answered yet.
    fn left(&self, cx: &App) -> bool {
        self.asked(cx).is_some_and(Tracker::lost)
    }
}

impl Eye {
    pub fn new(
        layer: &Entity<Layer>,
        (runs, trainers): (&Entity<Runs>, &Entity<Trainers>),
        notes: &Entity<Notes>,
        paths: &Paths,
        cx: &mut Context<Self>,
    ) -> Self {
        let in_game = layer.read(cx).in_game.clone();
        cx.subscribe(&in_game, |eye, _, event: &InGameEvent, cx| {
            match event {
                InGameEvent::Canvas(CanvasEvent::Input { .. }) => return,
                InGameEvent::Gone => {
                    eye.rest(cx);
                    eye.seeing = None;
                }
                _ => {}
            }
            eye.blind = false;
            let in_game = eye.in_game.read(cx);
            // From over the game into it.
            if in_game.world_over() && in_game.size().is_some() {
                eye.rest(cx);
            }
            eye.settle(cx);
        })
        .detach();
        cx.subscribe(runs, |eye, _, _: &GameEvent, cx| {
            eye.blind = false;
            eye.settle(cx);
        })
        .detach();
        cx.observe(runs, |eye, _, cx| eye.settle(cx)).detach();
        // The HUD takes no note: one it held back shows after it.
        cx.observe(layer, |eye, layer, cx| {
            let over = layer.read(cx).is_over();
            if std::mem::replace(&mut eye.over, over) && !over {
                eye.returned(cx);
            }
        })
        .detach();
        Self {
            in_game,
            layer: layer.clone(),
            runs: runs.clone(),
            trainers: trainers.clone(),
            notes: notes.clone(),
            cameras: Cameras::load(paths),
            seeing: None,
            blind: false,
            over: false,
        }
    }

    /// The user goes back into the game: a map that waits for the camera has them look around, also after none was found.
    fn returned(&mut self, cx: &mut Context<Self>) {
        let awaited = self.seeing.as_ref().is_some_and(|seeing| seeing.awaited(cx));
        if awaited && self.search().is_some_and(|search| search.camera == Camera::Unfound) {
            self.rest(cx);
            self.settle(cx);
        }
        let Some(search) = self.seeing.as_mut().and_then(|seeing| seeing.search.as_mut()) else { return };
        search.turning |= awaited && search.camera == Camera::Looked;
        if search.turning {
            self.notes.update(cx, |notes, cx| notes.look_around(cx));
        }
    }

    fn search(&self) -> Option<&Search> {
        self.seeing.as_ref()?.search.as_ref()
    }

    /// How it stands with the camera.
    pub fn camera(&self, cx: &App) -> Key {
        match self.search().map(|search| search.camera) {
            None if self.seeing.as_ref().is_some_and(|seeing| !seeing.wanted(cx)) => key::OVERLAY_WORLD_NEEDS,
            None if !self.blind => key::OVERLAY_WORLD_WAITS,
            Some(Camera::Looked) => key::OVERLAY_WORLD_LOOKS,
            Some(Camera::Found) => key::OVERLAY_WORLD_SEES,
            None | Some(Camera::Unfound) => key::OVERLAY_WORLD_UNFOUND,
        }
    }

    pub fn sees(&self) -> bool {
        self.search().is_some_and(|search| search.camera == Camera::Found)
    }

    /// How the trainer's places lie in the camera's world, once known.
    pub fn fit(&self) -> Option<Fit> {
        self.seeing.as_ref()?.fit
    }

    /// How many metres behind the player it hangs, once a look around has told.
    pub fn behind(&self) -> Option<f32> {
        Some(self.seeing.as_ref()?.hang?.behind)
    }

    /// The camera is what tells the player's place, not a trainer.
    pub fn places(&self, cx: &App) -> bool {
        self.seeing.as_ref().is_some_and(|seeing| seeing.wanted(cx) && seeing.asked(cx).is_none())
    }

    /// Whether `find` has a game to look in.
    pub fn finds(&self, cx: &App) -> bool {
        self.seeing.as_ref().is_some_and(|seeing| seeing.wanted(cx))
    }

    /// Looks for the camera anew, back in the game: none was found, or a wrong one, and the pins float.
    pub fn find(&mut self, cx: &mut Context<Self>) {
        let Some(seeing) = &mut self.seeing else { return };
        // Only a trainer that is asked teaches it anew.
        if seeing.asked(cx).is_some() {
            (seeing.fit, seeing.fitting) = (None, Fitting::default());
        }
        let plays = seeing.plays(cx);
        self.cameras.edit(&seeing.game, |camera| camera.paths = Default::default());
        self.rest(cx);
        // Else once the player is back.
        if plays {
            self.look(true, cx);
        }
        self.layer.read(cx).leave();
    }

    /// Looks for the camera while it is wanted.
    fn settle(&mut self, cx: &mut Context<Self>) {
        let sees = !self.blind && self.in_game.read(cx).opens_world(cx);
        let live = self.runs.read(cx).live_run().filter(|_| sees).map(|(game, run)| (game.clone(), run));
        if self.seeing.as_ref().map(|seeing| &seeing.run) != live.as_ref().map(|(_, run)| run) {
            // A trainer joins or leaves the play: the camera followed stays.
            let stays = live.as_ref().is_some_and(|(_, run)| self.seeing.as_ref().is_some_and(|seeing| seeing.run.eye == run.eye));
            if !stays {
                self.rest(cx);
            }
            let kept = self.seeing.take().filter(|_| stays);
            self.seeing = live.map(|(game, run)| {
                let opened = self.open(game, run, cx);
                match kept {
                    // One this play has disproved stays so.
                    Some(Seeing { fit, search, .. }) => Seeing { fit, search, ..opened },
                    None => opened,
                }
            });
        }
        let Some(seeing) = &self.seeing else { return };
        let fitted = seeing.fit.is_some() && seeing.run.told().is_none();
        if fitted != seeing.run.fitted.is_some() {
            return self.runs.update(cx, |runs, cx| runs.set_fitted(fitted, cx));
        }
        let wanted = seeing.wanted(cx);
        match &seeing.search {
            None if wanted && seeing.plays(cx) => self.look(false, cx),
            // One found is cheap to follow, and only play finds it anew: a map opened later shows the player at once.
            Some(search) if search.camera == Camera::Found => {}
            // Nor is it looked for in a menu or a loading screen.
            Some(_) if !wanted || seeing.left(cx) => self.rest(cx),
            _ => {}
        }
    }

    fn open(&self, game: GameId, run: MapRun, cx: &mut Context<Self>) -> Seeing {
        let mut trackers: Vec<_> = run.eyes().map(|own| cx.observe(own, |eye, _, cx| eye.settle(cx))).collect();
        if let Some(tracker) = run.told() {
            trackers.push(cx.observe(tracker, |eye, _, cx| eye.settle(cx)));
            trackers.push(cx.subscribe(tracker, |eye, tracker, _: &Tracked, cx| {
                eye.settle(cx);
                if let Some(place) = tracker.read(cx).place() {
                    eye.fixed(place, cx);
                }
            }));
        }
        let client::camera::Camera { fit, hang, .. } = self.cameras.of(&game);
        Seeing { game, run, fit, fitting: Fitting::default(), hang, orbit: Orbit::new(hang.is_some()), search: None, _trackers: trackers }
    }

    /// Ends the search.
    fn rest(&mut self, cx: &mut Context<Self>) {
        let Some(search) = self.seeing.as_mut().and_then(|seeing| seeing.search.take()) else { return };
        if search.turning {
            self.notes.update(cx, |notes, cx| notes.world_left(cx));
        }
        self.in_game.update(cx, |in_game, _| in_game.close_world());
        self.lose(cx);
        cx.notify();
    }

    /// `now`: whatever the game's cursor says.
    fn look(&mut self, now: bool, cx: &mut Context<Self>) {
        let Some(seeing) = &mut self.seeing else { return };
        let paths = self.cameras.of(&seeing.game).paths;
        let mut sights = match self.in_game.update(cx, |in_game, cx| in_game.open_world(&paths, now, cx)) {
            Ok(sights) => sights,
            Err(failure) => {
                self.blind = true;
                log::warn!("the game's camera is not looked for: {failure}");
                return self.settle(cx);
            }
        };
        log::debug!("the game's camera is looked for, by {} ways known", paths.len());
        let sights = cx.spawn(async move |eye, cx| {
            while let Some(sight) = sights.next().await {
                if eye.update(cx, |eye, cx| eye.sighted(sight, cx)).is_err() {
                    return;
                }
            }
            // Its window went, as when no window can go over this game.
            let ended = |eye: &mut Self, cx: &mut Context<Self>| {
                eye.blind = true;
                eye.settle(cx);
            };
            eye.update(cx, ended).ok();
        });
        let looks = cx.spawn(async move |eye, cx| {
            while eye.update(cx, |eye, cx| eye.turn(cx)).is_ok() {
                cx.background_executor().timer(EVERY).await;
            }
        });
        seeing.search = Some(Search { camera: Camera::Looked, turning: false, _sights: sights, _looks: looks });
        cx.emit(EyeEvent::Opened);
        cx.notify();
    }

    fn sighted(&mut self, sight: Sight, cx: &mut Context<Self>) {
        let Some(seeing) = &mut self.seeing else { return };
        let awaited = seeing.awaited(cx);
        let Seeing { game, search: Some(search), .. } = seeing else { return };
        log::debug!("the game's camera: {sight:?}");
        match sight {
            Sight::Turn => {
                search.turning = true;
                self.notes.update(cx, |notes, cx| notes.look_around(cx));
            }
            Sight::Found => {
                search.camera = Camera::Found;
                // Else nobody was asked, and nobody waits.
                if std::mem::take(&mut search.turning) || awaited {
                    self.notes.update(cx, |notes, cx| notes.world_found(cx));
                }
            }
            Sight::Lost => {
                search.camera = Camera::Looked;
                self.lose(cx);
                self.settle(cx);
            }
            Sight::Unfound => {
                (search.camera, search.turning) = (Camera::Unfound, false);
                self.notes.update(cx, |notes, cx| notes.world_unfound(cx));
            }
            Sight::Paths(paths) => self.cameras.edit(game, |camera| camera.paths = paths),
            Sight::Markless => {
                log::warn!("no pins in the world: this overlay in the game draws none");
                cx.emit(EyeEvent::Markless);
            }
        }
        cx.notify();
    }

    /// The trackers hear where the camera is and which way it looks.
    fn turn(&mut self, cx: &mut App) {
        let camera = self.in_game.read(cx).scene().and_then(|scene| scene.camera());
        let (Some(seeing), Some(camera)) = (&mut self.seeing, camera) else { return };
        if let Some(told) = seeing.orbit.add(camera).filter(|told| seeing.hang.is_none_or(|known| !known.near(*told, NUDGE))) {
            log::info!("the player is from the camera, in metres: {told:?}");
            seeing.hang = Some(told);
            self.cameras.edit(&seeing.game, |camera| camera.hang = Some(told));
        }
        let picked = self.trainers.read(cx).game_profile(&seeing.game).behind;
        let picked = picked.map(|behind| Hang { behind: behind.into(), aside: 0. });
        let Hang { behind, aside } = picked.or(seeing.hang).unwrap_or_default();
        let camera = camera.ahead(behind, aside);
        seeing.run.eye.update(cx, |eye, cx| eye.saw(Some(camera), cx));
        if let Some(tracker) = seeing.run.told() {
            tracker.update(cx, |tracker, cx| tracker.look(seeing.fit.map(|fit| fit.way(camera.forward)), cx));
        }
        if let (Some(fitted), Some(fit)) = (&seeing.run.fitted, seeing.fit) {
            let [at, forward] = [fit.to_game(camera.at), fit.way(camera.forward)].map(|told| told.map(|along| along as f32));
            fitted.update(cx, |fitted, cx| fitted.saw(Some(model::Camera { at, forward, ..camera }), cx));
        }
    }

    /// The camera is known no more: the trainer's player goes back to the way they walk.
    fn lose(&self, cx: &mut App) {
        let Some(seeing) = &self.seeing else { return };
        for eye in seeing.run.eyes() {
            eye.update(cx, |eye, cx| eye.saw(None, cx));
        }
        if let Some(tracker) = seeing.run.told() {
            tracker.update(cx, |tracker, cx| tracker.look(None, cx));
        }
    }

    /// The trainer told where the player is.
    fn fixed(&mut self, place: [f64; 3], cx: &mut Context<Self>) {
        let camera = self.in_game.read(cx).scene().and_then(|scene| scene.camera());
        let (Some(seeing), Some(camera)) = (&mut self.seeing, camera) else { return };
        seeing.fitting.add(place, camera.at);
        let fit = seeing.fitting.fit(seeing.fit);
        if std::mem::replace(&mut seeing.fit, fit) == fit {
            return;
        }
        let off = fit.map(|fit| seeing.fitting.off(&fit));
        log::info!("the camera at {:?}, the player at {place:?}: {fit:?}, off by {off:?}", camera.at);
        // One lost may be a long cutscene's doing: the kept one starts the next run.
        if fit.is_some() {
            self.cameras.edit(&seeing.game, |camera| camera.fit = fit);
        }
    }
}
