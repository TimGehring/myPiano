//! Seitenleiste, Abschnitt „Übe-Hilfen“ (Schritt 15): Vorzähler und Tempo steigern. Nur
//! Aufbau; Zustand und Regeln in `app::aids` und im Kern.

use super::hint::{Hint, emphasized, hinted, plain_text};
use super::sidebar::{Segment, info_box, info_button, segments, text_button};
use super::*;

use crate::aids::{MAX_PCT, MAX_STEP_PCT, MIN_PCT, MIN_STEP_PCT};
use crate::app::{RampField, aids_context};

/// Schalter als ganze Zeile (Beschriftung links, Pille rechts), Rolle `switch`. Aus
/// (`enabled == false`): ausgegraut mit Tooltip `why`.
fn switch_row(
    s: &State,
    key: &str,
    label: &str,
    on: bool,
    enabled: bool,
    why: Hint,
    action: fn(&mut State),
) -> El {
    let knob = el()
        .size(st::SWITCH_KNOB, st::SWITCH_KNOB)
        .radius(st::SWITCH_KNOB / 2.0)
        .fill(rgb(if on {
            st::SWITCH_KNOB_ON
        } else {
            st::SWITCH_KNOB_OFF
        }));
    let pad = (st::SWITCH_H - st::SWITCH_KNOB) / 2.0;
    let pill = row()
        .size(st::SWITCH_W, st::SWITCH_H)
        .radius(st::SWITCH_H / 2.0)
        .items_center()
        .px(pad)
        .fill(rgb(if on { st::SWITCH_ON } else { st::SWITCH_OFF }))
        .child(if on {
            knob.ml(st::SWITCH_W - st::SWITCH_KNOB - 2.0 * pad)
        } else {
            knob
        });
    let line = row()
        .key(key)
        .role("switch")
        .label(label)
        .checked(on)
        .w_full()
        .h(st::HAND_BTN)
        .gap(8.0)
        .items_center()
        .radius(st::RADIUS_SEGMENT)
        .child(
            text(label)
                .font(st::SMALL)
                .color(rgb(st::TEXT_2))
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .child(pill);
    if enabled {
        line.focusable(true)
            .hover(rgba(st::WHITE, st::HOVER_ALPHA))
            .on_press(move |s: &mut State| action(s))
    } else {
        hinted(line.disabled(true).opacity(0.6), s, key, why)
    }
}

/// Stepper „− Wert +“ mit Beschriftung; an den Grenzen ausgegraut mit Tooltip.
fn stepper(s: &State, field: RampField, value: u32, (min, max): (u32, u32), unit: u32) -> El {
    let (key, label) = match field {
        RampField::Start => ("ramp-start", "Start"),
        RampField::Target => ("ramp-target", "Ziel"),
        RampField::Step => ("ramp-step", "Schritt"),
    };
    let button = |up: bool| {
        let key = format!("{key}-{}", if up { "up" } else { "down" });
        let caption = if up { "+" } else { "−" };
        let name = format!("{label} {}", if up { "höher" } else { "tiefer" });
        let at_bound = if up { value >= max } else { value <= min };
        if at_bound {
            let edge = if up { "Höchster" } else { "Tiefster" };
            let limit = if up { max } else { min };
            text_button(
                s,
                &key,
                &name,
                Hint::new(
                    format!("{edge} Wert erreicht"),
                    format!("{label}: {limit} % ist die Grenze."),
                ),
                caption,
            )
            .disabled(true)
            .opacity(0.6)
        } else {
            let by = if up { 1 } else { -1 };
            text_button(
                s,
                &key,
                &name,
                Hint::short(format!(
                    "{label} um {unit} % {}",
                    if up { "höher" } else { "tiefer" }
                )),
                caption,
            )
            .on_press(move |s: &mut State| s.nudge_ramp(field, by))
        }
    };
    let shown = format!("{value} %");
    row()
        .key(key)
        .w_full()
        .h(st::HAND_BTN)
        .gap(4.0)
        .items_center()
        .child(
            text(label)
                .font(st::SMALL)
                .color(rgb(st::TEXT_3))
                .grow(1.0)
                .min_w(0.0),
        )
        .child(button(false))
        .child(
            el().key(format!("{key}-value"))
                .role("text")
                .label(shown.as_str())
                .min_w(44.0)
                .center()
                .child(
                    text(shown.as_str())
                        .font(st::BODY_MEDIUM)
                        .color(rgb(st::TEXT)),
                ),
        )
        .child(button(true))
}

/// Übe-Hilfen: Kopf mit „i“, Vorzähler (Segment, „vor jedem Loop-Durchlauf“), Tempo steigern
/// (Schalter, Stepper, „nur wenn fehlerfrei“), Kontext-Satz.
pub(super) fn aids_panel(s: &State) -> El {
    let heading = row()
        .w_full()
        .items_center()
        .child(
            text("Übe-Hilfen")
                .font(st::SMALL)
                .color(rgb(st::TEXT_3))
                .grow(1.0),
        )
        .child(info_button(s, InfoTopic::Aids));
    let mut panel = col().key("aids").mx(16.0).mt(14.0).gap(6.0).child(heading);
    if s.info == Some(InfoTopic::Aids) {
        panel = panel.child(info_box(InfoTopic::Aids));
    }

    // Vorzähler
    let bars = s.aids.count_in.bars;
    let pick: fn(&mut State, usize) = |s, i| s.set_count_in_bars(i as u32);
    let options = [
        ("count-in-off", "Aus"),
        ("count-in-1", "1 Takt"),
        ("count-in-2", "2 Takte"),
    ];
    let count_in = segments(
        "count-in",
        "Vorzähler",
        options
            .iter()
            .enumerate()
            .map(|(i, &(key, label))| Segment {
                key,
                label,
                selected: bars as usize == i,
                action: pick,
                arg: i,
            })
            .collect(),
    )
    .grow(1.0)
    .min_w(0.0);
    panel = panel.child(
        row()
            .w_full()
            .gap(8.0)
            .items_center()
            .child(
                text("Vorzähler")
                    .font(st::SMALL)
                    .color(rgb(st::TEXT_3))
                    .w(st::AIDS_LABEL_W),
            )
            .child(count_in),
    );
    if s.aids.count_in.on() {
        let each = s.aids.count_in.each_pass;
        panel = panel.child(switch_row(
            s,
            "count-in-each",
            "vor jedem Loop-Durchlauf",
            each,
            true,
            Hint::short(""),
            |s| s.set_count_in_each_pass(!s.aids.count_in.each_pass),
        ));
    }

    // Tempo steigern
    let ramp = s.aids.ramp.settings;
    panel = panel.child(switch_row(
        s,
        "ramp",
        "Tempo steigern",
        ramp.on,
        ramp.on || s.ramp_available(),
        Hint::new(
            "Setze einen Loop mit A und B",
            "Tempo steigern macht jeden Loop-Durchlauf etwas schneller. Ohne Loop gibt es keine \
             Durchläufe.",
        ),
        State::toggle_ramp,
    ));
    if ramp.on {
        panel = panel
            .child(stepper(
                s,
                RampField::Start,
                ramp.start_pct,
                (MIN_PCT, MAX_PCT),
                crate::aids::PCT_STEP,
            ))
            .child(stepper(
                s,
                RampField::Target,
                ramp.target_pct,
                (MIN_PCT, MAX_PCT),
                crate::aids::PCT_STEP,
            ))
            .child(stepper(
                s,
                RampField::Step,
                ramp.step_pct,
                (MIN_STEP_PCT, MAX_STEP_PCT),
                1,
            ))
            .child(switch_row(
                s,
                "ramp-clean",
                "nur wenn fehlerfrei",
                ramp.clean_only,
                s.ramp_clean_available(),
                Hint::new(
                    "Braucht ein MIDI-Keyboard",
                    "Nur mit Keyboard weiß myPiano, ob ein Durchlauf fehlerfrei war. Ohne \
                     steigt das Tempo nach jedem Durchlauf.",
                ),
                State::toggle_ramp_clean,
            ));
    }

    if let Some(context) = aids_context(s.aids.count_in, ramp.on, s.ramp_status()) {
        panel = panel.child(
            col()
                .key("aids-context")
                .role("text")
                .label(plain_text(&context))
                .w_full()
                .px(12.0)
                .py(10.0)
                .radius(st::RADIUS_CONTROL)
                .fill(rgb(st::CONTEXT_BG))
                .child(emphasized(&context, st::HINT_BODY, st::TEXT_2, st::TEXT)),
        );
    }
    panel
}
