//! Übe-Hilfen: Vorzähler und „Tempo steigern“ (Seitenleiste, iPad-Panel und Tempo-Popover).

use crate::aids::RampStatus;
use crate::app::RampField;

pub struct Aids {
    pub heading: &'static str,
    pub count_in: &'static str,
    pub off: &'static str,
    pub one_bar: &'static str,
    pub two_bars: &'static str,
    pub each_pass: &'static str,
    /// Kontext-Sätze (mit `**fett**`); Takte als „1 Takt“/„2 Takte“.
    pub count_in_each: fn(&str) -> String,
    pub count_in_start: fn(&str) -> String,
    pub ramp_status: fn(RampStatus) -> String,
    pub ramp_needs_loop_keys: &'static str,
    pub ramp_needs_loop_touch: &'static str,
    pub ramp: &'static str,
    pub ramp_why_keys_title: &'static str,
    pub ramp_why_keys_body: &'static str,
    pub ramp_why_touch_title: &'static str,
    pub ramp_why_touch_body: &'static str,
    pub clean_only: &'static str,
    pub clean_why_title: &'static str,
    pub clean_why_body: &'static str,
    pub field: fn(RampField) -> &'static str,
    /// Bedienungshilfe der Stepper-Knöpfe, mit Feldname.
    pub step_up: fn(&str) -> String,
    pub step_down: fn(&str) -> String,
    pub max_reached: &'static str,
    pub min_reached: &'static str,
    /// Feldname und Grenze in Prozent.
    pub limit: fn(&str, u32) -> String,
    /// Feldname und Schritt in Prozent.
    pub nudge_up: fn(&str, u32) -> String,
    pub nudge_down: fn(&str, u32) -> String,
    pub percent: fn(u32) -> String,
}

pub const DE: Aids = Aids {
    heading: "Übe-Hilfen",
    count_in: "Vorzähler",
    off: "Aus",
    one_bar: "1 Takt",
    two_bars: "2 Takte",
    each_pass: "vor jedem Loop-Durchlauf",
    count_in_each: |bars| format!("myPiano zählt **{bars}** vor, auch vor jedem Loop-Durchlauf."),
    count_in_start: |bars| format!("myPiano zählt vor dem Start **{bars}** vor."),
    ramp_status: |status| match status {
        RampStatus::Running { pass, pct, target } => format!(
            "Tempo steigern: **Durchlauf {pass} · {} % → {target} %**",
            pct.round()
        ),
        RampStatus::Reached { pass, .. } => {
            format!("Tempo steigern: **Durchlauf {pass} · Zieltempo erreicht**")
        }
    },
    ramp_needs_loop_keys: "Tempo steigern wirkt erst mit einem Loop: setze ihn mit **A** und \
                           **B**.",
    ramp_needs_loop_touch: "Tempo steigern wirkt erst mit einem Loop: halte dazu die \
                            **Fortschrittsleiste** gedrückt.",
    ramp: "Tempo steigern",
    ramp_why_keys_title: "Setze einen Loop mit A und B",
    ramp_why_keys_body: "Tempo steigern macht jeden Loop-Durchlauf etwas schneller. Ohne Loop \
                         gibt es keine Durchläufe.",
    ramp_why_touch_title: "Setze zuerst einen Loop",
    ramp_why_touch_body: "Halte die Fortschrittsleiste gedrückt, dann zieh die Griffe A und B. \
                          Ohne Loop gibt es keine Durchläufe.",
    clean_only: "nur wenn fehlerfrei",
    clean_why_title: "Braucht ein MIDI-Keyboard",
    clean_why_body: "Nur mit Keyboard weiß myPiano, ob ein Durchlauf fehlerfrei war. Ohne steigt \
                     das Tempo nach jedem Durchlauf.",
    field: |field| match field {
        RampField::Start => "Start",
        RampField::Target => "Ziel",
        RampField::Step => "Schritt",
    },
    step_up: |label| format!("{label} höher"),
    step_down: |label| format!("{label} tiefer"),
    max_reached: "Höchster Wert erreicht",
    min_reached: "Tiefster Wert erreicht",
    limit: |label, limit| format!("{label}: {limit} % ist die Grenze."),
    nudge_up: |label, unit| format!("{label} um {unit} % höher"),
    nudge_down: |label, unit| format!("{label} um {unit} % tiefer"),
    percent: |v| format!("{v} %"),
};
