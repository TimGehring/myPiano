//! Üben: Übemodus, Trennpunkt, Info-Boxen, Rollen „DU“/„APP“ (Seitenleiste und iPad-Panel).

use crate::hands::HandMode;

pub struct Practice {
    pub heading: &'static str,
    pub hand_modes: &'static str,
    pub hand_mode: fn(HandMode) -> &'static str,
    /// Kontext-Satz mit `**fett**`, ohne und mit Warte-Modus-Zusatz.
    pub context: fn(HandMode) -> &'static str,
    pub context_wait: fn(HandMode) -> &'static str,
    pub info_practice_label: &'static str,
    pub info_split_label: &'static str,
    pub info_aids_label: &'static str,
    pub practice_title: &'static str,
    pub practice_body: &'static str,
    pub split_title: &'static str,
    pub split_body: &'static str,
    pub aids_title: &'static str,
    /// Mit Tastenkürzel (V) bzw. ohne (Touch ohne Tastatur).
    pub aids_body_keys: &'static str,
    pub aids_body: &'static str,
    pub split: &'static str,
    pub auto: &'static str,
    /// Mit Notenname.
    pub split_at: fn(&str) -> String,
    pub split_at_body: &'static str,
    pub split_auto_title: &'static str,
    pub split_auto_body: &'static str,
    pub split_down: &'static str,
    pub split_down_hint: &'static str,
    pub split_min_title: &'static str,
    pub split_min_body: &'static str,
    pub split_up: &'static str,
    pub split_up_hint: &'static str,
    pub split_max_title: &'static str,
    pub split_max_body: &'static str,
    pub split_auto_button: &'static str,
    pub split_auto_hint: &'static str,
    /// Takte des Loops (Anfang, Ende).
    pub split_scope_bars: fn(usize, usize) -> String,
    pub split_scope_loop_title: &'static str,
    pub split_scope_loop_body: &'static str,
    /// Anzahl Abschnitte mit eigenem Trennpunkt.
    pub split_scope_song: fn(usize) -> String,
    pub split_scope_sections_title: &'static str,
    pub split_scope_sections_body: &'static str,
    pub split_reset_label: &'static str,
    pub split_reset_title: &'static str,
    pub split_reset_body: &'static str,
    pub split_reset: &'static str,
    pub role_you: &'static str,
    pub role_app: &'static str,
}

pub const DE: Practice = Practice {
    heading: "Üben",
    hand_modes: "Übemodus",
    hand_mode: |mode| match mode {
        HandMode::Right => "Rechte Hand",
        HandMode::Left => "Linke Hand",
        HandMode::Both => "Beide",
    },
    context: |mode| match mode {
        HandMode::Right => "Du spielst die **rechte Hand**. Die linke spielt myPiano leise mit.",
        HandMode::Left => "Du spielst die **linke Hand**. Die rechte spielt myPiano leise mit.",
        HandMode::Both => "Du spielst **beide Hände**. myPiano spielt nur die Begleitung.",
    },
    context_wait: |mode| match mode {
        HandMode::Right => {
            "Du spielst die **rechte Hand**. Die linke spielt myPiano leise mit. Im Warte-Modus \
             wartet es nur auf rechts."
        }
        HandMode::Left => {
            "Du spielst die **linke Hand**. Die rechte spielt myPiano leise mit. Im Warte-Modus \
             wartet es nur auf links."
        }
        HandMode::Both => {
            "Du spielst **beide Hände**. myPiano spielt nur die Begleitung. Im Warte-Modus \
             wartet es auf beide Hände."
        }
    },
    info_practice_label: "Was bedeutet Üben?",
    info_split_label: "Was ist der Trennpunkt?",
    info_aids_label: "Was sind Übe-Hilfen?",
    practice_title: "Übemodus",
    practice_body: "Wähle, welche Hand du spielst. Die andere Hand spielt myPiano mit und zeigt \
                    sie blass an.",
    split_title: "Trennpunkt",
    split_body: "Bei „Auto“ teilt myPiano die Noten nach Lage und Handspanne auf. Landen Noten \
                 in der falschen Hand, verschieb die Grenze mit − / + (mit Loop nur dort) oder \
                 klick bei Pause auf die Note. Gilt nur für diesen Song.",
    aids_title: "Übe-Hilfen",
    aids_body_keys: "Der Vorzähler klickt einen oder zwei Takte vor dem Start (Taste V), auf \
                     Wunsch vor jedem Loop-Durchlauf. Tempo steigern macht jeden Loop-Durchlauf \
                     etwas schneller, bis das Ziel erreicht ist. Beides gilt nur für diesen Song.",
    aids_body: "Der Vorzähler klickt einen oder zwei Takte vor dem Start, auf Wunsch vor jedem \
                Loop-Durchlauf. Tempo steigern macht jeden Loop-Durchlauf etwas schneller, bis \
                das Ziel erreicht ist. Beides gilt nur für diesen Song.",
    split: "Trennpunkt",
    auto: "Auto",
    split_at: |note| format!("Ab {note} spielt die rechte Hand"),
    split_at_body: "Darunter spielt die linke. „Auto“ trennt wieder automatisch.",
    split_auto_title: "Automatisch getrennt",
    split_auto_body: "Mit − / + legst du die Grenze selbst fest.",
    split_down: "Trennpunkt tiefer",
    split_down_hint: "Trennpunkt einen Halbton tiefer",
    split_min_title: "Tiefster Trennpunkt erreicht",
    split_min_body: "Tiefer als A0 geht nicht. Mit + oder „Auto“ zurück.",
    split_up: "Trennpunkt höher",
    split_up_hint: "Trennpunkt einen Halbton höher",
    split_max_title: "Höchster Trennpunkt erreicht",
    split_max_body: "Höher als C8 geht nicht. Mit − oder „Auto“ zurück.",
    split_auto_button: "Trennpunkt automatisch",
    split_auto_hint: "Wieder automatisch trennen",
    split_scope_bars: |a, b| {
        if a == b {
            format!("gilt für T. {a}")
        } else {
            format!("gilt für T. {a}–{b}")
        }
    },
    split_scope_loop_title: "Trennpunkt nur für den Loop",
    split_scope_loop_body: "− / + ändern nur diese Takte. Ohne Loop gilt der Trennpunkt für den \
                            ganzen Song.",
    split_scope_song: |n| match n {
        1 => "gilt für den ganzen Song außer 1 Abschnitt".to_string(),
        n => format!("gilt für den ganzen Song außer {n} Abschnitten"),
    },
    split_scope_sections_title: "Abschnitte mit eigenem Trennpunkt",
    split_scope_sections_body: "Sie sind auf der Fortschrittsleiste markiert. Setz dort einen \
                                Loop, um sie zu ändern.",
    split_reset_label: "Trennpunkt für den Loop zurücksetzen",
    split_reset_title: "Abschnitt zurücksetzen",
    split_reset_body: "Die Noten im Loop folgen wieder dem Trennpunkt des Songs, auch einzeln \
                       geänderte.",
    split_reset: "Zurücksetzen",
    role_you: "DU",
    role_app: "APP",
};
