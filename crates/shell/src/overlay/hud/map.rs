//! Keep the MAP cog short enough to use over the game.

use std::{cell::Cell, rc::Rc};

use client::{
    bindings::Global,
    map::world::{AIMS, BEHIND, MOST, RADII, Style},
};
use gpui_kit::{AnyElement, App, Entity, IntoElement, component::v_flex, prelude::*};
use i18n::{Arg, Key};
use tweak_ui::{
    Text, tokens,
    widgets::{Size, segmented, text},
};

use crate::{
    hotkeys::{GlobalCap, Hotkeys},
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
        let mut rows = vec![explained(on, key::WORLD_PINS_HELP, cx)];
        let pages = [key::WORLD_PINS, key::WORLD_HINTS, key::WORLD_CAMERA].map(|name| t(cx, name));
        let at = if now.on { page.get() } else { 2 };
        if now.on {
            let page = page.clone();
            rows.push(
                segmented("world-tabs", t(cx, key::OVERLAY_WORLD), pages, at, move |at, window, _| {
                    page.set(at);
                    window.refresh();
                })
                .size(Size::Sm)
                .into_any_element(),
            );
        }
        let mut add = |row, help| rows.push(explained(row, help, cx));
        match at {
            0 => {
                let styles = [(Style::Medal, key::WORLD_MEDAL), (Style::Diamond, key::WORLD_DIAMOND), (Style::Flag, key::WORLD_FLAG)];
                let labels = styles.map(|(_, name)| t(cx, name));
                let shown = styles.iter().position(|(style, _)| *style == now.style).unwrap_or(0);
                let choose = pref(&settings, |prefs, style| prefs.world.style = style);
                let style = segmented("world-style", t(cx, key::WORLD_STYLE), labels, shown, move |at, window, cx| {
                    choose(styles[at].0, cx);
                    window.refresh();
                })
                .size(Size::Sm);
                add(style.into_any_element(), key::WORLD_STYLE_HELP);
                let radius = tf(cx, key::OVERLAY_NEARBY_METRES, &[("n", Arg::Num(f64::from(now.radius)))]);
                let widen = pref(&settings, |prefs, radius| prefs.world.radius = radius);
                add(stops_row("world-radius", key::OVERLAY_WORLD_RADIUS, &RADII, now.radius, radius, widen, cx), key::WORLD_RADIUS_HELP);
                let crowd = pref(&settings, |prefs, most| prefs.world.most = most);
                let shown = digits(cx, &now.most.to_string()).into();
                add(stops_row("world-most", key::OVERLAY_WORLD_MOST, &MOST, now.most, shown, crowd, cx), key::WORLD_MOST_HELP);
                let level = pref(&settings, |prefs, on| prefs.world.heightless = on);
                add(switch_row("world-heightless", key::OVERLAY_WORLD_HEIGHTLESS, now.heightless, level, cx), key::WORLD_LEVEL_HELP);
                let labels = pref(&settings, |p, v| p.world.labels = v);
                add(switch_row("world-labels", key::WORLD_LABELS, now.labels, labels, cx), key::WORLD_LABELS_HELP);
            }
            1 => {
                let hints = pref(&settings, |p, v| p.world.hints = v);
                add(switch_row("world-keys", key::WORLD_KEYS, now.hints, hints, cx), key::WORLD_KEYS_HELP);
                if now.hints {
                    let found = pref(&settings, |p, v| p.world.found = v);
                    add(switch_row("world-found", key::WORLD_FOUND, now.found, found, cx), key::WORLD_FOUND_HELP);
                    let track = pref(&settings, |p, v| p.world.track = v);
                    add(switch_row("world-track", key::WORLD_TRACK, now.track, track, cx), key::WORLD_TRACK_HELP);
                    let travel = pref(&settings, |p, v| p.world.teleport = v);
                    add(switch_row("world-travel", key::MAP_TELEPORT, now.teleport, travel, cx), key::WORLD_TRAVEL_HELP);
                    let edit = pref(&settings, |p, v| p.world.edit = v);
                    add(switch_row("world-edit", key::WORLD_EDIT, now.edit, edit, cx), key::WORLD_EDIT_HELP);
                }
            }
            _ => {
                if now.on {
                    add(key_row(&pins[0], cx), key::HOTKEYS_PIN_THERE_HINT);
                    add(key_row(&pins[1], cx), key::HOTKEYS_PIN_PUT_HINT);
                    if let Some(game) = runs.read(cx).live_game().cloned() {
                        let aim = trainers.read(cx).game_profile(&game).aim.unwrap_or(0);
                        let trainers = trainers.clone();
                        let raise = move |aim, cx: &mut App| trainers.update(cx, |trainers, cx| trainers.set_aim(&game, aim, cx));
                        let shown = format!("{}%", digits(cx, &aim.to_string())).into();
                        add(stops_row("world-aim", key::OVERLAY_WORLD_AIM, &AIMS, aim, shown, raise, cx), key::WORLD_AIM_HELP);
                    }
                }
                // Camera maps need this even when pins are off.
                let finds = eye.read(cx).finds(cx);
                if let Some(game) = runs.read(cx).live_game().filter(|_| eye.read(cx).places(cx)).cloned() {
                    let behind = trainers.read(cx).game_profile(&game).behind.unwrap_or(0);
                    let metres = |label, n: f64| tf(cx, label, &[("n", Arg::Num(n))]);
                    let shown = match eye.read(cx).behind() {
                        _ if behind != 0 => metres(key::OVERLAY_NEARBY_METRES, behind.into()),
                        Some(told) => metres(key::OVERLAY_WORLD_BEHIND_TOLD, told.round().into()),
                        None => t(cx, key::OVERLAY_WORLD_BEHIND_AUTO),
                    };
                    let trainers = trainers.clone();
                    let hang = move |behind, cx: &mut App| trainers.update(cx, |trainers, cx| trainers.set_behind(&game, behind, cx));
                    add(stops_row("world-behind", key::OVERLAY_WORLD_BEHIND, &BEHIND, behind, shown, hang, cx), key::WORLD_BEHIND_HELP);
                }
                if now.on || finds {
                    let find = eye.clone();
                    let find = finds.then_some(move |cx: &mut App| find.update(cx, |eye, cx| eye.find(cx)));
                    add(press_row("world-camera", eye.read(cx).camera(cx), key::OVERLAY_WORLD_FIND, find, cx), key::WORLD_FIND_HELP);
                }
            }
        }
        rows
    })
}
