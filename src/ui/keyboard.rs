//! Akkordzeile und Klaviatur.

use super::*;

/// Akkordzeile: aktueller Akkord groß und genau in der Mitte, rechts daneben „→ nächster“
/// klein in text-3. Beide Texte sind `LiveText` und werden von der Display-Clock gesetzt (kein
/// View-Rebuild), der Pfeil blendet über `live_opacity` ein, wenn es einen nächsten gibt.
/// Links und rechts wachsen gleich, damit der aktuelle Akkord nicht wandert, wenn der nächste
/// breiter wird. `live_text_reflow`, weil `live_text` nur in die beim Aufbau gemessene Box malt
/// (Starttext "" = Breite 0); `instant_changes`, damit nichts animiert nachrutscht.
pub(super) fn chord_bar(s: &State, m: &Metrics) -> El {
    let (current, next) = if m.touch {
        (st::TOUCH_CHORD, st::TOUCH_NEXT_CHORD)
    } else if m.narrow {
        (st::CHORD_NARROW, st::NEXT_CHORD_NARROW)
    } else {
        (st::CHORD, st::NEXT_CHORD)
    };
    row()
        .key("chord-bar")
        .w(m.stage_w)
        .h(m.chord_h)
        .items_center()
        .child(el().grow(1.0).min_w(0.0))
        .child(
            text("")
                .key("chord")
                .font(current)
                .color(rgb(st::TEXT))
                .instant_changes()
                .live_text_reflow(&s.live.chord),
        )
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .pl(16.0)
                .gap(8.0)
                .items_center()
                .child(
                    text("→")
                        .key("next-arrow")
                        .font(next)
                        .color(rgb(st::TEXT_3))
                        .live_opacity(&s.live.next_chord_shown),
                )
                .child(
                    text("")
                        .key("next-chord")
                        .font(next)
                        .color(rgb(st::TEXT_3))
                        .instant_changes()
                        .live_text_reflow(&s.live.next_chord),
                )
                .child(pedal_mark(s, next)),
        )
}

/// „Ped.“ ganz rechts in der Akkordzeile, über dem Ende der Pedal-Spur: leuchtet, solange das
/// Haltepedal an der Position getreten ist (halb bei Halbpedal). Deckkraft per `Live` aus der
/// Display-Clock, kein View-Rebuild. Nur mit Pedal-Anzeige und Pedal in den sichtbaren Stimmen.
fn pedal_mark(s: &State, font: rune::TextStyle) -> El {
    if !s.show_pedal || s.pedal.is_empty() {
        return el();
    }
    row().grow(1.0).justify_end().child(
        text(s.texts().toolbar.pedal_mark)
            .key("pedal-mark")
            .font(font)
            .color(rgb(st::TEXT_2))
            .live_opacity(&s.live.pedal),
    )
}

pub(super) fn keyboard(s: &State, m: &Metrics) -> El {
    let keys = &m.keys;
    let white_h = m.keyboard_h;
    let black_h = m.black_key_h;
    let range = keys.range;
    let mut board = el().key("keyboard").size(keys.width(), white_h);
    // Weiße Tasten zuerst, schwarze darüber.
    let whites = range.iter().filter(|&m| !is_black(m));
    let blacks = range.iter().filter(|&m| is_black(m));
    for midi in whites.chain(blacks) {
        let black = is_black(midi);
        let (w, h) = if black {
            (keys.black_w, black_h)
        } else {
            (keys.white_w, white_h)
        };
        let radius = (w * 0.2).min(4.0);
        let mut key = el()
            .key(format!("key-{midi}"))
            .size(w, h)
            .absolute(keys.key_x(midi), 0.0)
            .radius(radius);
        key = if black {
            key.fill(rgb(st::KEY_BLACK))
        } else {
            key.fill(rgb(st::KEY_WHITE))
                .border(1.0, rgb(st::KEY_WHITE_BORDER))
        };
        // Glow-Arrays laufen über den ganzen Bereich der Timeline; der Zoom ist ein Teil davon.
        if let Some(i) = s.timeline.range.index(midi) {
            key = key.child(
                el().key(format!("glow-{midi}"))
                    .size(w, h)
                    .absolute(0.0, 0.0)
                    .radius(radius)
                    .live_fill(&s.live.key_color[i])
                    .live_opacity(&s.live.key_glow[i]),
            );
        }
        let live = s.timeline.range.index(midi);
        // Beschriftung nur an C, mit Oktave.
        let labeled = midi % 12 == 0 && s.show_note_names;
        let label = |color: El| {
            el().size(w, 14.0)
                .absolute(0.0, h - 18.0)
                .center()
                .child(color)
        };
        if labeled {
            key = key.child(label(
                text(s.note_naming().note_label(midi))
                    .font(st::KEY_NAME)
                    .color(rgb(st::KEY_LABEL)),
            ));
        }
        // Feedback eines Anschlags (grün/rot): kurz voll, dann ausblenden (`Live::pulse`). Liegt
        // über der Beschriftung und bringt eine eigene mit, in Weiß oder Dunkel nach Kontrast.
        if let Some(i) = live {
            let mut feedback = el()
                .key(format!("feedback-{midi}"))
                .size(w, h)
                .absolute(0.0, 0.0)
                .radius(radius)
                .live_fill(&s.live.key_feedback_color[i])
                .live_opacity(
                    s.live.key_feedback[i]
                        .smooth(Spring::new(0.06, 0.0))
                        .rest(Spring::new(0.35, 0.0)),
                );
            if labeled {
                feedback = feedback.child(label(
                    text(s.note_naming().note_label(midi))
                        .key(format!("feedback-label-{midi}"))
                        .font(st::KEY_NAME)
                        .live_text_color(&s.live.key_feedback_label[i]),
                ));
            }
            key = key.child(feedback);
        }
        // Auf dem Keyboard gedrückt: Ring weiß außen, dunkel innen (unabhängig vom Glow).
        if let Some(i) = live {
            let inner = st::PRESSED_RING_W;
            key = key.child(
                el().key(format!("pressed-{midi}"))
                    .size(w, h)
                    .absolute(0.0, 0.0)
                    .radius(radius)
                    .border(st::PRESSED_RING_W, rgb(st::PRESSED_RING_OUTER))
                    .live_opacity(&s.live.key_pressed[i])
                    .child(
                        el().size((w - 2.0 * inner).max(0.0), (h - 2.0 * inner).max(0.0))
                            .absolute(inner, inner)
                            .radius((radius - inner).max(0.0))
                            .border(st::PRESSED_RING_INNER_W, rgb(st::PRESSED_RING_INNER)),
                    ),
            );
        }
        board = board.child(key);
    }
    board
}
