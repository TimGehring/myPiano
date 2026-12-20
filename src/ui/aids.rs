//! Seitenleiste, Abschnitt „Übe-Hilfen“ (Schritt 15): Vorzähler und Tempo steigern. Nur
//! Aufbau; Zustand und Regeln in `app::aids` und im Kern.

use super::hint::{Hint, emphasized, hinted, plain_text};
use super::sidebar::{Segment, disabled_text_button, info_box, info_button, segments, text_button};
use super::*;

use crate::aids::{MAX_PCT, MAX_STEP_PCT, MIN_PCT, MIN_STEP_PCT};
use crate::app::{RampField, aids_context};

/// Ein Schalter für [`switch_row`]: Schlüssel, Beschriftung, Zustand, bedienbar, Grund wenn
/// nicht (Tooltip), Aktion.
struct Switch<'a> {
    key: &'a str,
    label: &'a str,
    on: bool,
    enabled: bool,
    why: Hint,
    action: fn(&mut State),
}

/// Schalter als ganze Zeile (Beschriftung links, Pille rechts), Rolle `switch`. Aus
/// (`enabled == false`): ausgegraut mit Tooltip `why`.
fn switch_row(c: Ctl, s: &State, sw: Switch) -> El {
    if c.touch {
        return touch_switch_row(s, sw);
    }
    let Switch {
        key,
        label,
        on,
        enabled,
        why,
        action,
    } = sw;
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

/// [`switch_row`] auf Touch: Zeile 44 pt, Pille 44 × 26 pt.
fn touch_switch_row(s: &State, sw: Switch) -> El {
    let Switch {
        key,
        label,
        on,
        enabled,
        why,
        action,
    } = sw;
    let pad = (st::TOUCH_SWITCH_H - st::TOUCH_SWITCH_KNOB) / 2.0;
    let knob = el()
        .size(st::TOUCH_SWITCH_KNOB, st::TOUCH_SWITCH_KNOB)
        .radius(st::TOUCH_SWITCH_KNOB / 2.0)
        .fill(rgb(if on {
            st::SWITCH_KNOB_ON
        } else {
            st::SWITCH_KNOB_OFF
        }));
    let pill = row()
        .size(st::TOUCH_SWITCH_W, st::TOUCH_SWITCH_H)
        .radius(st::TOUCH_SWITCH_H / 2.0)
        .items_center()
        .px(pad)
        .fill(rgb(if on { st::SWITCH_ON } else { st::SWITCH_OFF }))
        .child(if on {
            knob.ml(st::TOUCH_SWITCH_W - st::TOUCH_SWITCH_KNOB - 2.0 * pad)
        } else {
            knob
        });
    let line = row()
        .key(key)
        .role("switch")
        .label(label)
        .checked(on)
        .w_full()
        .h(st::TOUCH_TARGET)
        .gap(10.0)
        .items_center()
        .child(
            text(label)
                .font(st::TOUCH_LABEL)
                .color(rgb(st::TEXT_2))
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .child(pill);
    if enabled {
        line.focusable(true)
            .on_press(move |s: &mut State| action(s))
    } else {
        hinted_disabled(line.disabled(true).opacity(0.6), s, key, why)
    }
}

/// Stepper „− Wert +“ mit Beschriftung; an den Grenzen ausgegraut mit Tooltip.
fn stepper(
    c: Ctl,
    s: &State,
    field: RampField,
    value: u32,
    (min, max): (u32, u32),
    unit: u32,
) -> El {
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
            disabled_text_button(
                c,
                s,
                &key,
                &name,
                Hint::new(
                    format!("{edge} Wert erreicht"),
                    format!("{label}: {limit} % ist die Grenze."),
                ),
                caption,
            )
        } else {
            let by = if up { 1 } else { -1 };
            text_button(
                c,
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
    let (row_h, gap, label_font, value_w, value_font) = if c.touch {
        (
            st::TOUCH_TARGET,
            8.0,
            st::TOUCH_LABEL,
            60.0,
            st::TOUCH_BODY_MEDIUM,
        )
    } else {
        (st::HAND_BTN, 4.0, st::SMALL, 44.0, st::BODY_MEDIUM)
    };
    row()
        .key(key)
        .w_full()
        .h(row_h)
        .gap(gap)
        .items_center()
        .child(
            text(label)
                .font(label_font)
                .color(rgb(st::TEXT_3))
                .grow(1.0)
                .min_w(0.0),
        )
        .child(button(false))
        .child(
            el().key(format!("{key}-value"))
                .role("text")
                .label(shown.as_str())
                .min_w(value_w)
                .center()
                .child(text(shown.as_str()).font(value_font).color(rgb(st::TEXT))),
        )
        .child(button(true))
}

/// Übe-Hilfen: Kopf mit „i“, Vorzähler (Segment, „vor jedem Loop-Durchlauf“), Tempo steigern
/// (Schalter, Stepper, „nur wenn fehlerfrei“), Kontext-Satz.
pub(super) fn aids_panel(c: Ctl, s: &State) -> El {
    let heading = row()
        .w_full()
        .items_center()
        .child(
            text("Übe-Hilfen")
                .font(if c.touch { st::TOUCH_LABEL } else { st::SMALL })
                .color(rgb(st::TEXT_3))
                .grow(1.0),
        )
        .child(info_button(c, s, InfoTopic::Aids));
    let mut panel = col().key("aids").mx(c.mx).mt(c.mt).gap(6.0).child(heading);
    if s.info == Some(InfoTopic::Aids) {
        panel = panel.child(info_box(s, InfoTopic::Aids));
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
        c,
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
                    .font(if c.touch { st::TOUCH_LABEL } else { st::SMALL })
                    .color(rgb(st::TEXT_3))
                    .w(if c.touch { 80.0 } else { st::AIDS_LABEL_W }),
            )
            .child(count_in),
    );
    if s.aids.count_in.on() {
        let each = s.aids.count_in.each_pass;
        panel = panel.child(switch_row(
            c,
            s,
            Switch {
                key: "count-in-each",
                label: "vor jedem Loop-Durchlauf",
                on: each,
                enabled: true,
                why: Hint::short(""),
                action: |s| s.set_count_in_each_pass(!s.aids.count_in.each_pass),
            },
        ));
    }

    let ramp = s.aids.ramp.settings;
    panel = ramp_rows(c, s, panel);

    if let Some(context) = aids_context(s.aids.count_in, ramp.on, s.ramp_status(), s.keys_known()) {
        panel = panel.child(context_box(c, "aids-context", &context));
    }
    panel
}

/// Kontext-Satz in einer Fläche (mit `**fett**`).
fn context_box(c: Ctl, key: &str, context: &str) -> El {
    col()
        .key(key)
        .role("text")
        .label(plain_text(context))
        .w_full()
        .px(12.0)
        .py(10.0)
        .radius(if c.touch {
            st::TOUCH_RADIUS
        } else {
            st::RADIUS_CONTROL
        })
        .fill(rgb(if c.touch {
            st::PANEL_CONTEXT_BG
        } else {
            st::CONTEXT_BG
        }))
        .child(emphasized(
            context,
            if c.touch {
                st::TOUCH_CONTEXT
            } else {
                st::HINT_BODY
            },
            st::TEXT_2,
            st::TEXT,
        ))
}

/// Tempo steigern ohne Vorzähler (Touch: im Tempo-Popover), mit eigenem Kontext-Satz.
pub(super) fn ramp_section(s: &State) -> El {
    let c = Ctl::TOUCH;
    let ramp = s.aids.ramp.settings;
    let mut section = ramp_rows(c, s, col().key("ramp-section").w_full().gap(6.0));
    let no_count_in = crate::playback::CountInSettings {
        bars: 0,
        ..s.aids.count_in
    };
    if let Some(context) = aids_context(no_count_in, ramp.on, s.ramp_status(), s.keys_known()) {
        section = section.child(context_box(c, "ramp-context", &context));
    }
    section
}

/// Tempo steigern: Schalter, bei an Start/Ziel/Schritt und „nur wenn fehlerfrei“.
fn ramp_rows(c: Ctl, s: &State, mut panel: El) -> El {
    let ramp = s.aids.ramp.settings;
    panel = panel.child(switch_row(
        c,
        s,
        Switch {
            key: "ramp",
            label: "Tempo steigern",
            on: ramp.on,
            enabled: ramp.on || s.ramp_available(),
            why: if s.keys_known() {
                Hint::new(
                    "Setze einen Loop mit A und B",
                    "Tempo steigern macht jeden Loop-Durchlauf etwas schneller. Ohne Loop gibt es \
                     keine Durchläufe.",
                )
            } else {
                Hint::new(
                    "Setze zuerst einen Loop",
                    "Halte die Fortschrittsleiste gedrückt, dann zieh die Griffe A und B. Ohne Loop \
                     gibt es keine Durchläufe.",
                )
            },
            action: State::toggle_ramp,
        },
    ));
    if ramp.on {
        panel = panel
            .child(stepper(
                c,
                s,
                RampField::Start,
                ramp.start_pct,
                (MIN_PCT, MAX_PCT),
                crate::aids::PCT_STEP,
            ))
            .child(stepper(
                c,
                s,
                RampField::Target,
                ramp.target_pct,
                (MIN_PCT, MAX_PCT),
                crate::aids::PCT_STEP,
            ))
            .child(stepper(
                c,
                s,
                RampField::Step,
                ramp.step_pct,
                (MIN_STEP_PCT, MAX_STEP_PCT),
                1,
            ))
            .child(switch_row(
                c,
                s,
                Switch {
                    key: "ramp-clean",
                    label: "nur wenn fehlerfrei",
                    on: ramp.clean_only,
                    enabled: s.ramp_clean_available(),
                    why: Hint::new(
                        "Braucht ein MIDI-Keyboard",
                        "Nur mit Keyboard weiß myPiano, ob ein Durchlauf fehlerfrei war. Ohne \
                         steigt das Tempo nach jedem Durchlauf.",
                    ),
                    action: State::toggle_ramp_clean,
                },
            ));
    }
    panel
}
