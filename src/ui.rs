//! Aufbau der View: Steuerleiste, Stimmen-Seitenleiste, Notenrolle, Klaviatur. Nur Aufbau,
//! keine Logik.
//!
//! Die Notenrolle ist EINE Ebene in Song-Koordinaten in einem geclippten Viewport. Bewegt wird sie
//! ausschließlich über `live_offset`, der Tasten-Glow über `live_opacity` (siehe
//! `display_clock`). Während der Wiedergabe läuft `view()` deshalb nicht.

use rune::tok::{self, type_};
use rune::{Color, Cx, Drag, El, FileDialogOptions, ScrollSpec, TextStyle, Tx, col, el, row, text};

use crate::keys::{KeyLayout, is_black};
use crate::song::mix::Preset;
use crate::theory::{note_label, note_name};
use crate::{MIDI_EXTENSIONS, ProgressDrag, State};

const PADDING: f32 = 20.0;
const GAP: f32 = 12.0;
const CONTROLS_H: f32 = 36.0;
const MAX_WHITE_KEY_W: f32 = 56.0;
const MIN_ROLL_H: f32 = 120.0;
/// Höhe der Fortschrittsleiste unter der Bedienleiste.
const PROGRESS_H: f32 = 22.0;
/// Mindestabstand zweier Taktstriche auf der Leiste; bei engeren Takten nur jeder n-te.
const MIN_TICK_GAP: f32 = 4.0;
/// Loop-Bereich auf der Leiste (an/aus) und Hintergrund der Leiste.
const LOOP_ON_RGB: u32 = 0x3f8f5f;
const LOOP_OFF_RGB: u32 = 0x3a3d44;
const PROGRESS_BG: u32 = 0x23252b;
const TICK_RGB: u32 = 0x4a4d55;
/// Höhe der Akkordleiste zwischen Roll und Klaviatur.
const CHORD_H: f32 = 40.0;
/// Schriftgröße des aktuellen und des nächsten Akkords.
const CHORD_FONT: f32 = 30.0;
const NEXT_CHORD_FONT: f32 = 20.0;
/// Notennamen nur, wenn der Balken groß genug für ein Label ist.
const NAME_MIN_W: f32 = 14.0;
const NAME_MIN_H: f32 = 16.0;
/// Hintergrund der Notenrolle.
const ROLL_BG: u32 = 0x15161a;
/// Breite der Stimmen-Seitenleiste.
const SIDEBAR_W: f32 = 272.0;
/// Breite einer Schalter-Spalte („Sehen“, „Hören“).
const SWITCH_COL_W: f32 = 44.0;

/// Dunkle Schrift für Notennamen auf hellen Balken.
const LABEL_DARK: u32 = 0x15161a;
const LABEL_LIGHT: u32 = 0xffffff;
/// Balken auf schwarzen Tasten sind dunkler (Anteil der Spurfarbe), wie bisher.
const BLACK_KEY_SHADE: f64 = 0.55;

/// Feste Farbe pro Stimme (Index = `Song::voices`), danach wiederholt. Gesättigte, helle Töne mit
/// großem Farbtonabstand (Blau, Orange, Grün, Rosa, Violett, Gelb, Türkis, Braun-Orange), alle
/// mit Kontrast ≥ 4.5 : 1 auf [`ROLL_BG`]. Blau/Orange zuerst: die häufigste Kombination
/// (Melodie/Begleitung) ist auch bei Rot-Grün-Schwäche gut unterscheidbar.
pub const TRACK_COLORS: [u32; 8] = [
    0x4c9dff, 0xff9f40, 0x3fcf7f, 0xff6b8b, 0xb48cff, 0xe8cf4a, 0x2ec8d8, 0xd99a6c,
];

/// Balkenfarbe (sRGB) einer Note: Farbe der Stimme, auf schwarzen Tasten abgedunkelt.
pub fn note_rgb(voice: usize, black_key: bool) -> u32 {
    let rgb = TRACK_COLORS[voice % TRACK_COLORS.len()];
    if black_key {
        scale_rgb(rgb, BLACK_KEY_SHADE)
    } else {
        rgb
    }
}

/// Schriftfarbe für einen Notennamen auf `fill`: weiß oder dunkel, je nachdem was mehr
/// Kontrast hat.
pub fn label_rgb(fill: u32) -> u32 {
    if contrast(LABEL_LIGHT, fill) >= contrast(LABEL_DARK, fill) {
        LABEL_LIGHT
    } else {
        LABEL_DARK
    }
}

fn scale_rgb(rgb: u32, f: f64) -> u32 {
    let ch = |shift: u32| ((f64::from((rgb >> shift) & 0xff) * f).round() as u32).min(255) << shift;
    ch(16) | ch(8) | ch(0)
}

/// Relative Leuchtdichte nach WCAG 2.
fn luminance(rgb: u32) -> f64 {
    let channel = |shift: u32| {
        let c = f64::from((rgb >> shift) & 0xff) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

/// Kontrastverhältnis nach WCAG 2 (1 bis 21).
fn contrast(a: u32, b: u32) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    s.view_builds.set(s.view_builds.get() + 1);
    let t = tok::theme(true);
    let (win_w, win_h) = cx.window_size();
    let sidebar_w = if s.show_voices { SIDEBAR_W + GAP } else { 0.0 };
    let stage_w = (win_w - 2.0 * PADDING - sidebar_w).max(200.0);
    let layout = KeyLayout::fit(s.timeline.range, stage_w, MAX_WHITE_KEY_W);
    let white_h = (layout.white_w * 5.0).clamp(80.0, 150.0);
    let roll_h = (win_h - 2.0 * PADDING - CONTROLS_H - PROGRESS_H - CHORD_H - white_h - 4.0 * GAP)
        .max(MIN_ROLL_H);
    let progress_w = (win_w - 2.0 * PADDING).max(200.0);
    let stage = col()
        .w(stage_w)
        .gap(GAP)
        .items_center()
        .child(note_roll(s, &layout, roll_h))
        .child(chord_bar(s, layout.width()))
        .child(keyboard(s, &layout, white_h));
    let mut main = row().gap(GAP);
    if s.show_voices {
        main = main.child(voice_panel(s, roll_h + CHORD_H + 2.0 * GAP + white_h));
    }
    col()
        .w_full()
        .h_full()
        .padding(PADDING)
        .gap(GAP)
        .fill(t.bg)
        .child(controls(s))
        .child(progress_bar(s, progress_w))
        .child(main.child(stage))
        // Drag-and-drop einer MIDI-Datei irgendwo aufs Fenster; andere Dateien prallen ab.
        .accepts_extensions(&MIDI_EXTENSIONS)
        .on_drop_files(|s: &mut State, files, _| {
            if let Some(path) = files.first() {
                s.open_song(path);
            }
        })
}

/// Dialog „Öffnen…“ für eine MIDI-Datei.
fn open_dialog(_: &mut State, tx: &mut Tx) {
    let options = FileDialogOptions {
        title: "Song öffnen".into(),
        ..Default::default()
    }
    .filter("MIDI", &MIDI_EXTENSIONS);
    tx.open_files(options, |s: &mut State, result, _| match result {
        Ok(Some(files)) => {
            if let Some(path) = files.first() {
                s.open_song(path);
            }
        }
        Ok(None) => {}
        Err(e) => s.song_notice = Some(format!("Dialog: {e}")),
    });
}

fn button_base(key: &'static str, label: &'static str) -> El {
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
        .child(text(label).font(type_::LABEL).color(t.text))
}

fn button(key: &'static str, label: &'static str, on_press: fn(&mut State)) -> El {
    button_base(key, label).on_press(move |s: &mut State| on_press(s))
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
        .child(
            button_base("open", "Öffnen…")
                .on_press(|s: &mut State, tx: &mut Tx| open_dialog(s, tx)),
        )
        .child(button("voices-toggle", "Stimmen", |s| {
            s.show_voices = !s.show_voices
        }))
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

/// Fortschrittsleiste über den ganzen Song: Taktstriche, Loop-Bereich (an: grün, aus: grau),
/// Positionsmarke. Die Marke bewegt sich nur über `live_offset` (Display-Clock), Striche und
/// Bereich ändern sich nur mit Song, Loop oder Fenstergröße. Klick/Ziehen springt (Seek erst
/// beim Loslassen), Shift+Ziehen zieht einen Loop auf (siehe [`State::progress_drag`]).
fn progress_bar(s: &State, width: f32) -> El {
    s.live.set_progress_width(width);
    let duration = s.timeline.duration_s.max(1e-9);
    let x_of = |t: f64| ((t / duration) as f32 * width).clamp(0.0, width);
    let mut bar = el()
        .key("progress")
        .role("slider")
        .label("Position im Song")
        .size(width, PROGRESS_H)
        .radius(4.0)
        .fill(Color::srgb(PROGRESS_BG))
        .clip_soft(0.0);
    if let Some((span, on)) = s
        .loop_preview
        .map(|l| (l, true))
        .or(s.loop_range.map(|l| (l, s.loop_on)))
    {
        let (x0, x1) = (x_of(span.start), x_of(span.end));
        bar = bar.child(
            el().key(if on { "loop-on" } else { "loop-off" })
                .size((x1 - x0).max(2.0), PROGRESS_H)
                .absolute(x0, 0.0)
                .fill(Color::srgb(if on { LOOP_ON_RGB } else { LOOP_OFF_RGB })),
        );
    }
    let starts = s.bars.starts();
    let spacing = width / starts.len().max(1) as f32;
    let every = (MIN_TICK_GAP / spacing.max(1e-3)).ceil().max(1.0) as usize;
    for &t in starts.iter().step_by(every).skip(1) {
        if t >= duration {
            break;
        }
        bar = bar.child(
            el().size(1.0, PROGRESS_H * 0.5)
                .absolute(x_of(t), PROGRESS_H * 0.25)
                .fill(Color::srgb(TICK_RGB)),
        );
    }
    bar.child(
        el().key("progress-marker")
            .size(2.0, PROGRESS_H)
            .absolute(-1.0, 0.0)
            .fill(Color::WHITE)
            .live_offset(&s.live.progress_offset),
    )
    .on_drag(|s: &mut State, d: &mut Drag, tx: &mut Tx| {
        let w = d.w.max(1.0);
        let live_only = s.progress_drag(ProgressDrag {
            phase: d.phase,
            at: d.x / w,
            start: d.start_x / w,
            shift: d.press_mods().shift,
            cancelled: d.cancelled(),
        });
        if live_only {
            tx.live_only();
        }
    })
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
        let fill = note_rgb(note.voice, is_black(note.midi));
        let mut bar = el()
            .size(width, height)
            .absolute(layout.key_x(note.midi) + inset, top)
            .radius((width * 0.25).min(5.0))
            .fill(Color::srgb(fill));
        if s.show_note_names && width >= NAME_MIN_W && height >= NAME_MIN_H {
            bar = bar.center().child(
                text(note_name(note.midi))
                    .font(type_::LABEL)
                    .color(Color::srgb(label_rgb(fill))),
            );
        }
        layer = layer.child(bar);
    }
    let roll = el()
        .key("roll")
        .size(layout.width(), roll_h)
        .fill(Color::srgb(ROLL_BG))
        .radius(8.0)
        .clip_soft(0.0)
        .child(layer);
    let notices = [
        ("song-notice", s.song_notice.as_deref()),
        ("audio-notice", s.audio_notice.as_deref()),
    ];
    let mut stack = col().absolute(12.0, 10.0).gap(6.0);
    for (key, notice) in notices {
        if let Some(notice) = notice {
            stack = stack.child(
                el().key(key)
                    .px(10.0)
                    .py(6.0)
                    .radius(6.0)
                    .fill(Color::srgb(0x3a2a12))
                    .child(text(notice).font(type_::LABEL).color(Color::srgb(0xffc266))),
            );
        }
    }
    roll.child(stack)
}

/// Akkordleiste über der Klaviatur: aktueller Akkord groß, der nächste blass daneben. Beide
/// Texte sind `LiveText` und werden von der Display-Clock gesetzt (kein View-Rebuild).
/// `live_text_reflow`, weil `live_text` nur in die beim Aufbau gemessene Box malt (Starttext ""
/// = Breite 0); `instant_changes`, damit der nächste Akkord nicht animiert nachrutscht.
fn chord_bar(s: &State, width: f32) -> El {
    let t = tok::theme(true);
    row()
        .key("chord-bar")
        .w(width)
        .h(CHORD_H)
        .gap(16.0)
        .px(4.0)
        .center_y()
        .child(
            text("")
                .key("chord")
                .font(TextStyle::new(CHORD_FONT, 650.0))
                .color(t.text)
                .instant_changes()
                .live_text_reflow(&s.live.chord),
        )
        .child(
            text("")
                .key("next-chord")
                .font(TextStyle::new(NEXT_CHORD_FONT, 500.0))
                .color(t.text_secondary)
                .opacity(0.6)
                .instant_changes()
                .live_text_reflow(&s.live.next_chord),
        )
}

/// Seitenleiste: Songtitel, Presets, Liste der Stimmen mit Farbpunkt, Name, Notenanzahl und den
/// Schaltern „Sehen“ und „Hören“.
fn voice_panel(s: &State, height: f32) -> El {
    let t = tok::theme(true);
    let kit = rune_kit::Kit::neutral(true);
    let mut presets = row().gap(6.0);
    for preset in Preset::ALL {
        presets = presets.child(
            el().key(preset.key())
                .role("button")
                .label(preset.label())
                .focusable(true)
                .px(10.0)
                .py(6.0)
                .radius(6.0)
                .fill(t.control_off)
                .hover(t.hover)
                .on_press(move |s: &mut State| s.apply_preset(preset))
                .child(text(preset.label()).font(type_::LABEL).color(t.text)),
        );
    }
    let column_head = |label: &'static str| {
        el().w(SWITCH_COL_W).center().child(
            text(label)
                .font(type_::MONO_CAPTION)
                .color(t.text_secondary),
        )
    };
    // Gleicher Abstand wie in den Zeilen, damit die Köpfe über den Schaltern stehen.
    let header = row()
        .gap(8.0)
        .center_y()
        .child(
            text("Stimme")
                .font(type_::MONO_CAPTION)
                .color(t.text_secondary)
                .grow(1.0),
        )
        .child(column_head("Sehen"))
        .child(column_head("Hören"));

    let mut list = col().key("voice-list").w_full().gap(2.0);
    for (i, voice) in s.song.voices.iter().enumerate() {
        let mix = s.mix[i];
        let dot = el()
            .size(10.0, 10.0)
            .radius(5.0)
            .fill(Color::srgb(note_rgb(i, false)));
        let names = col()
            .grow(1.0)
            .child(text(voice.name.as_str()).font(type_::LABEL).color(t.text))
            .child(
                text(match voice.note_count {
                    1 => "1 Note".to_string(),
                    n => format!("{n} Noten"),
                })
                .font(type_::MONO_CAPTION)
                .color(t.text_secondary),
            );
        let switch = |key: String, label: String, on: bool, toggle: fn(&mut State, usize)| {
            el().w(SWITCH_COL_W).center().child(
                rune_kit::Switch::new(on)
                    .key(key)
                    .label(label)
                    .hide_label()
                    .on_toggle(move |s: &mut State| toggle(s, i))
                    .build(&kit),
            )
        };
        list = list.child(
            row()
                .key(format!("voice-{i}"))
                .w_full()
                .gap(8.0)
                .py(4.0)
                .center_y()
                .child(dot)
                .child(names)
                .child(switch(
                    format!("see-{i}"),
                    format!("{} sehen", voice.name),
                    mix.visible,
                    State::toggle_visible,
                ))
                .child(switch(
                    format!("hear-{i}"),
                    format!("{} hören", voice.name),
                    mix.audible,
                    State::toggle_audible,
                )),
        );
    }
    if s.song.voices.is_empty() {
        list = list.child(
            text("Keine Noten im Song")
                .font(type_::LABEL)
                .color(t.text_secondary),
        );
    }
    col()
        .key("voices")
        .w(SIDEBAR_W)
        .h(height)
        .padding(12.0)
        .gap(10.0)
        .radius(8.0)
        .fill(t.card)
        .child(
            text(s.song_title.as_str())
                .key("song-title")
                .font(type_::SECTION)
                .color(t.text),
        )
        .child(presets)
        .child(header)
        .child(
            el().w_full()
                .grow(1.0)
                .scroll(ScrollSpec::default())
                .child(list),
        )
}

fn keyboard(s: &State, layout: &KeyLayout, white_h: f32) -> El {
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
        let glow = range
            .index(midi)
            .map(|i| (&s.live.key_glow[i], &s.live.key_color[i]));
        let mut key = el()
            .key(format!("key-{midi}"))
            .size(w, h)
            .absolute(layout.key_x(midi), 0.0)
            .radius(radius)
            .fill(base);
        if let Some((glow, color)) = glow {
            key = key.child(
                el().key(format!("glow-{midi}"))
                    .size(w, h)
                    .radius(radius)
                    .live_fill(color)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_colors_stand_out_on_the_roll() {
        for c in TRACK_COLORS {
            assert!(
                contrast(c, ROLL_BG) >= 4.5,
                "{c:06x}: {}",
                contrast(c, ROLL_BG)
            );
        }
    }

    #[test]
    fn track_colors_are_distinct_and_repeat() {
        let mut sorted = TRACK_COLORS.to_vec();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), TRACK_COLORS.len());
        assert_eq!(note_rgb(0, false), note_rgb(TRACK_COLORS.len(), false));
        assert_ne!(note_rgb(0, false), note_rgb(1, false));
    }

    #[test]
    fn note_names_are_readable_on_every_bar() {
        for track in 0..TRACK_COLORS.len() {
            for black in [false, true] {
                let fill = note_rgb(track, black);
                let c = contrast(label_rgb(fill), fill);
                assert!(c >= 4.5, "track {track} black {black}: {c}");
            }
        }
    }
}
