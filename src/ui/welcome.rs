//! Erster Start (Spezifikation Abschnitt 3): solange die Bibliothek leer ist, oder auf Wunsch
//! aus Hilfe → Erste Schritte. Ersetzt Fortschrittsleiste, Seitenleiste und Startbildschirm.

use super::*;

/// Eine Karte: Nummer, Titel, Etikett rechts, Text, hervorgehoben (der Schritt „jetzt“).
pub struct Step {
    pub title: &'static str,
    pub tag: &'static str,
    pub text: &'static str,
    pub current: bool,
    /// Erledigt (Keyboard schon verbunden): ✓ statt der Nummer.
    pub done: bool,
}

/// Text der ersten Karte: Der Doppelklick geht im Dateimanager des Systems.
const OPEN_STEP: &str = if cfg!(target_os = "windows") {
    "Eine MIDI-Datei (.mid) hier hineinziehen oder „Öffnen“ wählen. \
     Doppelklick im Explorer geht auch."
} else {
    "Eine MIDI-Datei (.mid) hier hineinziehen oder „Öffnen“ wählen. \
     Doppelklick im Finder geht auch."
};

/// iPad: Öffnen über die Auswahl oder aus der Dateien-App („Teilen“).
const OPEN_STEP_TOUCH: &str = "Eine MIDI-Datei (.mid) über „Datei auswählen…“ öffnen. Aus der \
     Dateien-App geht auch „Teilen › myPiano“.";

/// Die drei Schritte; ist schon ein Keyboard verbunden, zeigt Karte 3 ✓ „verbunden“. `touch`:
/// Texte fürs iPad (kein Ziehen ins Fenster, Panel statt Seitenleiste).
pub fn welcome_steps(keyboard_connected: bool, touch: bool) -> [Step; 3] {
    [
        Step {
            title: "Song öffnen",
            tag: "jetzt",
            text: if touch { OPEN_STEP_TOUCH } else { OPEN_STEP },
            current: true,
            done: false,
        },
        Step {
            title: "Stimmen prüfen",
            tag: "automatisch",
            text: if touch {
                "myPiano erkennt das Klavier und zeigt es an. Die Band spielt leise mit. \
                 Im Panel ☰ kannst du das ändern."
            } else {
                "myPiano erkennt das Klavier und zeigt es an. Die Band spielt leise mit. \
                 Links in der Seitenleiste kannst du das ändern."
            },
            current: false,
            done: false,
        },
        Step {
            title: "Keyboard anschließen",
            tag: if keyboard_connected {
                "verbunden"
            } else {
                "optional"
            },
            text: "Mit einem MIDI-Keyboard spielst du mit: Der Warte-Modus hält an, bis du \
                   die richtige Taste triffst.",
            current: false,
            done: keyboard_connected,
        },
    ]
}

fn step_card(i: usize, step: &Step, w: Option<f32>) -> El {
    let (bg, border, num_bg, num_color) = if step.current {
        (
            st::WELCOME_CURRENT_BG,
            st::WELCOME_CURRENT_BORDER,
            st::ACCENT,
            st::BG,
        )
    } else {
        (
            st::WELCOME_CARD_BG,
            st::WELCOME_CARD_BORDER,
            st::HINT_BG,
            st::HINT_TEXT,
        )
    };
    let number = if step.done {
        "✓".to_owned()
    } else {
        (i + 1).to_string()
    };
    let head = row()
        .w_full()
        .gap(10.0)
        .items_center()
        .child(
            el().size(st::WELCOME_NUMBER, st::WELCOME_NUMBER)
                .radius(st::WELCOME_NUMBER / 2.0)
                .center()
                .fill(rgb(num_bg))
                .child(text(number).font(st::BODY_BOLD).color(rgb(num_color))),
        )
        .child(
            text(step.title)
                .font(st::CARD_TITLE)
                .color(rgb(st::TEXT))
                .grow(1.0)
                .min_w(0.0),
        )
        .child(
            text(step.tag)
                .key(format!("welcome-tag-{i}"))
                .font(st::SMALL)
                .color(rgb(st::TEXT_3)),
        );
    let card = col()
        .key(format!("welcome-step-{i}"))
        .gap(10.0)
        .padding(20.0)
        .radius(st::WELCOME_CARD_RADIUS)
        .fill(rgb(bg))
        .border(1.0, rgb(border))
        .child(head)
        .child(text(step.text).font(st::BODY).color(rgb(st::TEXT_2)).wrap());
    match w {
        Some(w) => card.w(w),
        None => card.w_full(),
    }
}

/// Willkommen: Titel, drei Karten (schmal untereinander), Ablagefläche mit „Datei
/// auswählen…“, Tipp zu ?. Scrollt, wenn das Fenster zu niedrig ist.
pub(super) fn welcome_screen(s: &State, m: &Metrics) -> El {
    let body_h = m.body_h
        + if m.touch {
            st::TOUCH_PROGRESS_H
        } else {
            st::PROGRESS_H
        };
    let content_w = (m.window_w - 2.0 * 48.0).clamp(280.0, st::WELCOME_MAX_W);
    let steps = welcome_steps(s.input.device().is_some(), s.touch);
    let side_by_side = content_w >= st::WELCOME_CARDS_ROW_MIN_W;
    let mut cards = if side_by_side {
        row().w_full().gap(16.0).items_start()
    } else {
        col().w_full().gap(12.0)
    };
    let card_w = side_by_side.then(|| (content_w - 2.0 * 16.0) / 3.0);
    for (i, step) in steps.iter().enumerate() {
        cards = cards.child(step_card(i, step, card_w));
    }
    let choose = el()
        .key("welcome-open")
        .role("button")
        .label("Datei auswählen…")
        .focusable(true)
        .h(if s.touch { st::TOUCH_TARGET } else { 36.0 })
        .px(16.0)
        .radius(st::RADIUS_CONTROL)
        .center()
        .fill(rgb(st::PRIMARY_BTN))
        .hover(rgba(st::BLACK, st::PRIMARY_HOVER_ALPHA))
        .on_press(|s: &mut State, tx: &mut Tx| open_dialog(s, tx))
        .child(
            text("Datei auswählen…")
                .font(st::BODY_BOLD)
                .color(rgb(st::PRIMARY_BTN_TEXT)),
        );
    let drop = col()
        .key("welcome-drop")
        .w_full()
        .h(st::DROP_ZONE_H)
        .gap(14.0)
        .items_center()
        .justify_center()
        .radius(st::DROP_ZONE_RADIUS)
        .fill(rgb(st::SURFACE))
        .border(2.0, rgb(st::DROP_ZONE_BORDER))
        .border_dash(6.0, 5.0)
        .child(icon(&icons::UPLOAD, 36.0).color(rgb(st::TEXT_2)))
        .child(
            text(if s.touch {
                "MIDI-Datei öffnen"
            } else {
                "MIDI-Datei hierher ziehen"
            })
            .font(st::WELCOME_SUBTITLE)
            .color(rgb(st::TEXT)),
        )
        .child(choose);
    let tip = row()
        .key("welcome-tip")
        .gap(4.0)
        .items_center()
        .child(text("Tipp: Drück").font(st::SMALL).color(rgb(st::TEXT_3)))
        .child(keycap("?"))
        .child(
            text("für alle Tastenkürzel. Diese Übersicht findest du später unter Hilfe → Erste Schritte.")
                .font(st::SMALL)
                .color(rgb(st::TEXT_3))
                .shrink()
                .min_w(0.0)
                .wrap(),
        );
    let subtitle = if s.welcome_requested && !s.library.songs.is_empty() {
        "In drei Schritten zum ersten Üben."
    } else {
        "In drei Schritten zum ersten Üben. Diese Übersicht verschwindet, sobald du einen Song \
         geöffnet hast."
    };
    let mut head = col()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            text("Willkommen bei myPiano")
                .key("welcome-title")
                .font(st::WELCOME_TITLE)
                .color(rgb(st::TEXT)),
        )
        .child(
            text(subtitle)
                .font(st::WELCOME_SUBTITLE)
                .color(rgb(st::TEXT_2))
                .wrap(),
        );
    // Aus dem Menü geöffnet: zurück zur gewohnten Ansicht ohne Song zu öffnen.
    if s.welcome_requested {
        head = head.child(
            el().key("welcome-close")
                .role("button")
                .label("Schließen")
                .focusable(true)
                .h(if s.touch {
                    st::TOUCH_TARGET
                } else {
                    st::SMALL_BTN
                })
                .px(12.0)
                .radius(st::RADIUS_CONTROL)
                .center()
                .fill(rgb(st::SURFACE_2))
                .border(1.0, rgb(st::CONTROL_BORDER))
                .hover(rgba(st::WHITE, st::HOVER_ALPHA))
                .on_press(|s: &mut State| s.close_welcome())
                .child(
                    text(if s.keys_known() {
                        "Schließen (Esc)"
                    } else {
                        "Schließen"
                    })
                    .font(st::BODY_MEDIUM)
                    .color(rgb(st::TEXT)),
                ),
        );
    }
    let mut content = col()
        .w(content_w)
        .gap(28.0)
        .items_center()
        .child(head)
        .child(cards)
        .child(drop);
    // iPad ohne Tastatur: kein Tipp zu ?.
    if s.keys_known() {
        content = content.child(tip);
    }
    let content = content.child(notice_stack(s));
    col()
        .key("welcome")
        .w_full()
        .h(body_h)
        .scroll(ScrollSpec::default())
        .child(
            col()
                .w_full()
                .pt(56.0)
                .pb(40.0)
                .items_center()
                .child(content),
        )
}

/// Tastenkappe (auch in der Übersicht).
pub(super) fn keycap(caption: &str) -> El {
    el().min_w(28.0)
        .px(8.0)
        .py(3.0)
        .radius(6.0)
        .center()
        .fill(rgb(st::KEYCAP_BG))
        .border(1.0, rgb(st::KEYCAP_BORDER))
        .child(text(caption).font(st::KEYCAP).color(rgb(st::TEXT)))
}
