//! Keep the MAP cog short enough to use over the game.

use std::{cell::Cell, iter, rc::Rc};

use client::{
    bindings::Global,
    map::world::{self, AIMS, BEHIND, MOST, RADII, Style},
};
use gpui_kit::{AnyElement, App, Entity, IntoElement, component::v_flex, prelude::*};
use i18n::{Arg, Key};
use tweak_ui::{
    Text, tokens,
    widgets::{Size, segmented, text},
};

use crate::{
    hotkeys::{GlobalCap, Hotkeys, caption, hint},
    overlay::{
        docks::{Tweaks, key_row, pref, press_row, stops_row, switch_row},
        world::Eye,
    },
    run::Runs,
    settings::Settings,
    trainer::Trainers,
    ui::{
        key,
        text::{digits, t, tf},
    },
};

fn explained(row: AnyElement, help: Key, cx: &App) -> AnyElement {
    let tk = tokens(cx);
    let help = text(Text::Hint, t(cx, help), cx).text_color(tk.color.text_3).px(tk.u(2.)).pb(tk.u(2.));
    v_flex().child(row).child(help).into_any_element()
}

pub(super) fn tweaks(
    settings: &Entity<Settings>,
    eye: &Entity<Eye>,
    (runs, trainers): (&Entity<Runs>, &Entity<Trainers>),
    hotkeys: &Entity<Hotkeys>,
    cx: &mut App,
) -> Tweaks {
    let (settings, eye, runs, trainers) = (settings.clone(), eye.clone(), runs.clone(), trainers.clone());
    let pins = [Global::PinThere, Global::PinPut].map(|global| GlobalCap::make(global, true, hotkeys, cx));
    let page = Rc::new(Cell::new(0));
    Tweaks::new(move |cx| {
        let now = settings.read(cx).prefs().world;
        let on = switch_row("world-pins", key::OVERLAY_WORLD, now.on, pref(&settings, |prefs, on| prefs.world.on = on), cx);
        let camera = || camera_rows(&eye, (&runs, &trainers), now.on, cx);
        let rows = match page.get() {
            _ if !now.on => camera(),
            0 => look_rows(&settings, now, cx),
            1 => hint_rows(&settings, now, cx),
            _ => pins.iter().map(|cap| (key_row(cap, cx), hint(cap.read(cx).global()))).chain(camera()).collect(),
        };
        let rows = rows.into_iter().map(|(row, help)| explained(row, help, cx));
        let tabs = now.on.then(|| tabs(&page, cx));
        iter::once(explained(on, key::WORLD_PINS_HELP, cx)).chain(tabs).chain(rows).collect()
    })
}

/// Each with what it does.
type Rows = Vec<(AnyElement, Key)>;

fn tabs(page: &Rc<Cell<usize>>, cx: &App) -> AnyElement {
    let names = [key::WORLD_PINS, key::WORLD_HINTS, key::WORLD_CAMERA].map(|name| t(cx, name));
    let (at, page) = (page.get(), page.clone());
    let tabs = segmented("world-tabs", t(cx, key::OVERLAY_WORLD), names, at, move |at, window, _| {
        page.set(at);
        window.refresh();
    });
    tabs.size(Size::Sm).into_any_element()
}

fn look_rows(settings: &Entity<Settings>, now: world::Settings, cx: &App) -> Rows {
    let styles = [(Style::Medal, key::WORLD_MEDAL), (Style::Diamond, key::WORLD_DIAMOND), (Style::Flag, key::WORLD_FLAG)];
    let names = styles.map(|(_, name)| t(cx, name));
    let shown = styles.iter().position(|(style, _)| *style == now.style).unwrap_or(0);
    let choose = pref(settings, |prefs, style| prefs.world.style = style);
    let style = segmented("world-style", t(cx, key::WORLD_STYLE), names, shown, move |at, window, cx| {
        choose(styles[at].0, cx);
        window.refresh();
    });
    let radius = tf(cx, key::OVERLAY_NEARBY_METRES, &[("n", Arg::Num(f64::from(now.radius)))]);
    let widen = pref(settings, |prefs, radius| prefs.world.radius = radius);
    let most = digits(cx, &now.most.to_string()).into();
    let crowd = pref(settings, |prefs, most| prefs.world.most = most);
    let level = pref(settings, |prefs, on| prefs.world.heightless = on);
    let labels = pref(settings, |prefs, on| prefs.world.labels = on);
    vec![
        (style.size(Size::Sm).into_any_element(), key::WORLD_STYLE_HELP),
        (stops_row("world-radius", key::OVERLAY_WORLD_RADIUS, &RADII, now.radius, radius, widen, cx), key::WORLD_RADIUS_HELP),
        (stops_row("world-most", key::OVERLAY_WORLD_MOST, &MOST, now.most, most, crowd, cx), key::WORLD_MOST_HELP),
        (switch_row("world-heightless", key::OVERLAY_WORLD_HEIGHTLESS, now.heightless, level, cx), key::WORLD_LEVEL_HELP),
        (switch_row("world-labels", key::WORLD_LABELS, now.labels, labels, cx), key::WORLD_LABELS_HELP),
    ]
}

/// Which keys a pin under the crosshair names.
fn hint_rows(settings: &Entity<Settings>, mut now: world::Settings, cx: &App) -> Rows {
    let hints = pref(settings, |prefs, on| prefs.world.hints = on);
    let mut rows = vec![(switch_row("world-keys", key::WORLD_KEYS, now.hints, hints, cx), key::WORLD_KEYS_HELP)];
    type Field = fn(&mut world::Settings) -> &mut bool;
    let each: [(_, _, Field); 4] = [
        ("world-found", Global::PinFound, |world| &mut world.found),
        ("world-track", Global::PinTrack, |world| &mut world.track),
        ("world-travel", Global::PinTravel, |world| &mut world.teleport),
        ("world-edit", Global::PinEdit, |world| &mut world.edit),
    ];
    if !now.hints {
        return rows;
    }
    for (id, global, named) in each {
        let set = pref(settings, move |prefs, on| *named(&mut prefs.world) = on);
        rows.push((switch_row(id, caption(global), *named(&mut now), set, cx), hint(global)));
    }
    rows
}

/// Where the pin is put and the player stands. Camera maps need the camera even when `pins` are off.
fn camera_rows(eye: &Entity<Eye>, (runs, trainers): (&Entity<Runs>, &Entity<Trainers>), pins: bool, cx: &App) -> Rows {
    let (seen, live) = (eye.read(cx), runs.read(cx).live_game());
    let mut rows = Vec::new();
    if let Some(game) = live.filter(|_| pins).cloned() {
        let aim = trainers.read(cx).game_profile(&game).aim.unwrap_or(0);
        let trainers = trainers.clone();
        let raise = move |aim, cx: &mut App| trainers.update(cx, |trainers, cx| trainers.set_aim(&game, aim, cx));
        let shown = format!("{}%", digits(cx, &aim.to_string())).into();
        rows.push((stops_row("world-aim", key::OVERLAY_WORLD_AIM, &AIMS, aim, shown, raise, cx), key::WORLD_AIM_HELP));
    }
    if let Some(game) = live.filter(|_| seen.places(cx)).cloned() {
        let behind = trainers.read(cx).game_profile(&game).behind.unwrap_or(0);
        let metres = |label, n: f64| tf(cx, label, &[("n", Arg::Num(n))]);
        let shown = match seen.behind() {
            _ if behind != 0 => metres(key::OVERLAY_NEARBY_METRES, behind.into()),
            Some(told) => metres(key::OVERLAY_WORLD_BEHIND_TOLD, told.round().into()),
            None => t(cx, key::OVERLAY_WORLD_BEHIND_AUTO),
        };
        let trainers = trainers.clone();
        let hang = move |behind, cx: &mut App| trainers.update(cx, |trainers, cx| trainers.set_behind(&game, behind, cx));
        rows.push((stops_row("world-behind", key::OVERLAY_WORLD_BEHIND, &BEHIND, behind, shown, hang, cx), key::WORLD_BEHIND_HELP));
    }
    let finds = seen.finds(cx);
    if pins || finds {
        let eye = eye.clone();
        let find = finds.then_some(move |cx: &mut App| eye.update(cx, |eye, cx| eye.find(cx)));
        rows.push((press_row("world-camera", seen.camera(cx), key::OVERLAY_WORLD_FIND, find, cx), key::WORLD_FIND_HELP));
    }
    rows
}
