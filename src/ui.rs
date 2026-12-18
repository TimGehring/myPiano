//! Aufbau der View: Steuerleiste, Notenrolle, Klaviatur. Nur Aufbau, keine Logik.
//!
//! Die Notenrolle ist EINE Ebene in Song-Koordinaten in einem geclippten Viewport. Bewegt wird sie
//! ausschließlich über `live_offset`, der Tasten-Glow über `live_opacity` (siehe
//! `display_clock`). Während der Wiedergabe läuft `view()` deshalb nicht.

use rune::tok::{self, type_};
use rune::{Color, Cx, El, TextStyle, col, el, row, text};

use crate::State;
use crate::keys::{KeyLayout, NOTE_NAMES, is_black, note_label};

const PADDING: f32 = 20.0;
const GAP: f32 = 12.0;
const CONTROLS_H: f32 = 36.0;
const MAX_WHITE_KEY_W: f32 = 56.0;
const MIN_ROLL_H: f32 = 120.0;
/// Notennamen nur, wenn der Balken groß genug für ein Label ist.
const NAME_MIN_W: f32 = 14.0;
const NAME_MIN_H: f32 = 16.0;

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    s.view_builds.set(s.view_builds.get() + 1);
    let t = tok::theme(true);
    let (win_w, win_h) = cx.window_size();
    let layout = KeyLayout::fit(s.timeline.range, win_w - 2.0 * PADDING, MAX_WHITE_KEY_W);
    let white_h = (layout.white_w * 5.0).clamp(80.0, 150.0);
    let roll_h = (win_h - 2.0 * PADDING - CONTROLS_H - white_h - 2.0 * GAP).max(MIN_ROLL_H);
    col()
        .w_full()
        .h_full()
        .padding(PADDING)
        .gap(GAP)
        .items_center()
        .fill(t.bg)
        .child(controls(s))
        .child(note_roll(s, &layout, roll_h))
        .child(keyboard(s, &layout, white_h))
}

fn button(key: &'static str, label: &'static str, on_press: fn(&mut State)) -> El {
    let t = tok::theme(true);
    el().key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .px(14.0)
        .py(8.0)
        .radius(8.0)
        .fill(t.control_off)
        .hover(t.hover)
        .on_press(move |s: &mut State| on_press(s))
        .child(text(label).font(type_::LABEL).color(t.text))
}

fn controls(s: &State) -> El {
    let t = tok::theme(true);
    let kit = rune_kit::Kit::neutral(true);
    let play_label = if s.clock.is_playing() {
        "Pause"
    } else {
        "Play"
    };
    row()
        .h(CONTROLS_H)
        .gap(8.0)
        .center_y()
        .child(text("myPiano").font(type_::TITLE).color(t.text))
        .child(
            text("0:00 / 0:00")
                .key("time")
                .w(96.0)
                .font(type_::MONO_CAPTION)
                .color(t.text_secondary)
                .live_text(&s.live.time),
        )
        .child(button("play", play_label, State::toggle_play))
        .child(button("rewind", "Zurück", State::rewind))
        .child(text("Tempo").font(type_::LABEL).color(t.text_secondary))
        .child(
            rune_kit::Slider::new("speed", s.speed_pct)
                .range(25.0..=100.0)
                .step(5.0)
                .label("Tempo")
                .hide_label()
                .value_text(format!("{:.0} %", s.speed_pct))
                .width(140.0)
                .on_change(|s: &mut State, v, _| s.set_speed_pct(v))
                .build(&kit),
        )
        .child(
            text(format!("{:.0} %", s.speed_pct))
                .w(44.0)
                .font(type_::MONO_CAPTION)
                .color(t.text_secondary),
        )
        .child(button("names", "Notennamen", |s| {
            s.show_note_names = !s.show_note_names
        }))
}

/// Viewport (geclippt) mit einer Ebene, die alle Noten in Song-Koordinaten enthält:
/// Unterkante der Ebene = Song-Anfang, eine Note bei `start` liegt `start × px_pro_s` darüber.
/// `live_offset = [0, pos × px_pro_s]` schiebt die Ebene nach unten, sodass Noten bei `pos`
/// die Unterkante des Viewports (die Klaviatur) erreichen.
fn note_roll(s: &State, layout: &KeyLayout, roll_h: f32) -> El {
    let pps = s.timeline.px_per_s;
    let layer_h = (s.timeline.duration_s as f32 * pps).max(roll_h);
    let mut layer = el()
        .key("roll-layer")
        .size(layout.width(), layer_h)
        .absolute(0.0, roll_h - layer_h)
        .live_offset(&s.live.roll_offset);
    let inset = (layout.black_w * 0.08).clamp(1.0, 3.0);
    for note in s.notes.iter() {
        let height = (note.duration * pps).max(4.0);
        let width = layout.key_w(note.midi) - inset * 2.0;
        let top = layer_h - note.start * pps - height;
        let accent = tok::accent(note.track, true);
        let mut bar = el()
            .size(width, height)
            .absolute(layout.key_x(note.midi) + inset, top)
            .radius((width * 0.25).min(5.0))
            .fill(if is_black(note.midi) {
                accent.mix(Color::srgb(0x000000), 0.35)
            } else {
                accent
            });
        if s.show_note_names && width >= NAME_MIN_W && height >= NAME_MIN_H {
            bar = bar.center().child(
                text(NOTE_NAMES[(note.midi % 12) as usize])
                    .font(type_::LABEL)
                    .color(Color::srgb(0xffffff)),
            );
        }
        layer = layer.child(bar);
    }
    el().key("roll")
        .size(layout.width(), roll_h)
        .fill(Color::srgb(0x15161a))
        .radius(8.0)
        .clip_soft(0.0)
        .child(layer)
}

fn keyboard(s: &State, layout: &KeyLayout, white_h: f32) -> El {
    let accent = tok::accent(0, true);
    let black_h = white_h * 0.62;
    let range = s.timeline.range;
    let mut board = el().key("keyboard").size(layout.width(), white_h);
    // Weiße Tasten zuerst, schwarze darüber.
    let whites = range.iter().filter(|&m| !is_black(m));
    let blacks = range.iter().filter(|&m| is_black(m));
    for midi in whites.chain(blacks) {
        let black = is_black(midi);
        let (w, h) = if black {
            (layout.black_w, black_h)
        } else {
            (layout.white_w - 1.0, white_h)
        };
        let base = if black {
            Color::srgb(0x1b1b1f)
        } else {
            Color::srgb(0xf4f2ee)
        };
        let radius = (w * 0.2).min(4.0);
        let glow = range.index(midi).map(|i| &s.live.key_glow[i]);
        let mut key = el()
            .key(format!("key-{midi}"))
            .size(w, h)
            .absolute(layout.key_x(midi), 0.0)
            .radius(radius)
            .fill(base);
        if let Some(glow) = glow {
            key = key.child(
                el().key(format!("glow-{midi}"))
                    .size(w, h)
                    .radius(radius)
                    .fill(accent)
                    .live_opacity(glow),
            );
        }
        // Bei 88 Tasten ist nur für C Platz: dort Namen mit Oktave.
        if midi % 12 == 0 && s.show_note_names {
            let font = (w * 0.45).clamp(7.0, 12.0);
            key = key.child(
                el().size(w, font + 6.0)
                    .absolute(0.0, h - font - 8.0)
                    .center()
                    .child(
                        text(note_label(midi))
                            .font(TextStyle::new(font, 500.0))
                            .color(Color::srgb(0x6b6b70)),
                    ),
            );
        }
        board = board.child(key);
    }
    board
}
