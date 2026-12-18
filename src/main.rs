//! myPiano – Schritt 1: Prototyp mit MIDI-Import.
//! Zeichnet eine Klaviatur (C4–H5) und die Noten aus `assets/midi/test.mid`.
//! Mit den Buttons lässt sich die Zeit manuell vorspulen. Die echte Zeitachse folgt in Schritt 2.
//!
//! `cargo run` öffnet das Fenster; `cargo run -- --snap target/roll.png --scene later` rendert headless.

#![forbid(unsafe_code)]

mod song;

use rune::tok::{self, type_};
use rune::{AppSpec, Color, Cx, El, col, el, row, text};

const WHITE_KEY_W: f32 = 56.0;
const WHITE_KEY_H: f32 = 150.0;
const BLACK_KEY_W: f32 = 34.0;
const BLACK_KEY_H: f32 = 94.0;
const ROLL_H: f32 = 420.0;
const PX_PER_SECOND: f32 = 110.0;
const FIRST_MIDI: u8 = 60; // C4
const OCTAVES: u8 = 2;
const KEY_COUNT: u8 = OCTAVES * 12;
const STAGE_W: f32 = (OCTAVES as f32) * 7.0 * WHITE_KEY_W;

/// German note names (H instead of B), indexed by pitch class.
const NOTE_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "H",
];

/// Fest verdrahtet, bis es einen Dateidialog gibt.
const SONG_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/midi/test.mid");

/// A note as the roll draws it (seconds as `f32`, only keys on the keyboard).
struct RollNote {
    midi: u8,
    start: f32,
    duration: f32,
}

/// Loads the song and keeps only notes inside the keyboard range C4–H5 for now.
fn load_roll_notes(path: &str) -> Vec<RollNote> {
    let song = match song::Song::load(path) {
        Ok(song) => song,
        Err(e) => {
            eprintln!("{path}: {e}");
            return Vec::new();
        }
    };
    eprint!("{path}: {}", song.track_summary());
    let keys = FIRST_MIDI..FIRST_MIDI + KEY_COUNT;
    let (inside, outside): (Vec<_>, Vec<_>) =
        song.notes.iter().partition(|n| keys.contains(&n.midi));
    if !outside.is_empty() {
        eprintln!("{} Noten außerhalb von C4–H5 ignoriert", outside.len());
    }
    inside
        .into_iter()
        .map(|n| RollNote {
            midi: n.midi,
            start: n.start_s as f32,
            duration: n.duration_s as f32,
        })
        .collect()
}

struct State {
    time: f32,
    show_note_names: bool,
    song: Vec<RollNote>,
}

fn initial_state() -> State {
    State {
        time: 0.0,
        show_note_names: true,
        song: load_roll_notes(SONG_PATH),
    }
}

fn is_black(midi: u8) -> bool {
    matches!(midi % 12, 1 | 3 | 6 | 8 | 10)
}

/// Index of the white key at or directly left of `midi`.
fn white_index(midi: u8) -> u8 {
    const WITHIN_OCTAVE: [u8; 12] = [0, 0, 1, 1, 2, 3, 3, 4, 4, 5, 5, 6];
    let octave = (midi - FIRST_MIDI) / 12;
    octave * 7 + WITHIN_OCTAVE[(midi % 12) as usize]
}

fn key_x(midi: u8) -> f32 {
    let x = white_index(midi) as f32 * WHITE_KEY_W;
    if is_black(midi) {
        x + WHITE_KEY_W - BLACK_KEY_W / 2.0
    } else {
        x
    }
}

fn key_w(midi: u8) -> f32 {
    if is_black(midi) {
        BLACK_KEY_W
    } else {
        WHITE_KEY_W
    }
}

fn is_sounding(s: &State, midi: u8) -> bool {
    s.song
        .iter()
        .any(|n| n.midi == midi && s.time >= n.start && s.time < n.start + n.duration)
}

fn note_roll(s: &State) -> El {
    let accent = tok::accent(0, true);
    let mut roll = el()
        .key("roll")
        .size(STAGE_W, ROLL_H)
        .fill(Color::srgb(0x15161a))
        .radius(8.0);
    for note in &s.song {
        // Bottom edge of the note hits the keyboard when `time == note.start`.
        let bottom = ROLL_H - (note.start - s.time) * PX_PER_SECOND;
        let height = note.duration * PX_PER_SECOND;
        let top = bottom - height;
        if bottom < 0.0 || top > ROLL_H {
            continue;
        }
        let inset = 3.0;
        let mut bar = el()
            .size(
                key_w(note.midi) - inset * 2.0,
                height.min(ROLL_H - top.max(0.0)),
            )
            .absolute(key_x(note.midi) + inset, top.max(0.0))
            .radius(5.0)
            .fill(if is_black(note.midi) {
                accent.mix(Color::srgb(0x000000), 0.35)
            } else {
                accent
            });
        if s.show_note_names {
            bar = bar.center().child(
                text(NOTE_NAMES[(note.midi % 12) as usize])
                    .font(type_::LABEL)
                    .color(Color::srgb(0xffffff)),
            );
        }
        roll = roll.child(bar);
    }
    roll
}

fn keyboard(s: &State) -> El {
    let accent = tok::accent(0, true);
    let mut board = el().key("keyboard").size(STAGE_W, WHITE_KEY_H);
    // White keys first, black keys on top.
    let keys: Vec<u8> = (FIRST_MIDI..FIRST_MIDI + KEY_COUNT).collect();
    for &midi in keys
        .iter()
        .filter(|&&m| !is_black(m))
        .chain(keys.iter().filter(|&&m| is_black(m)))
    {
        let black = is_black(midi);
        let base = if black {
            Color::srgb(0x1b1b1f)
        } else {
            Color::srgb(0xf4f2ee)
        };
        let fill = if is_sounding(s, midi) { accent } else { base };
        let mut key = el()
            .key(format!("key-{midi}"))
            .size(
                key_w(midi) - if black { 0.0 } else { 2.0 },
                if black { BLACK_KEY_H } else { WHITE_KEY_H },
            )
            .absolute(key_x(midi), 0.0)
            .radius(4.0)
            .fill(fill);
        if !black && s.show_note_names {
            let name = format!("{}{}", NOTE_NAMES[(midi % 12) as usize], midi / 12 - 1);
            key = key.child(
                text(name)
                    .font(type_::LABEL)
                    .color(Color::srgb(0x6b6b70))
                    .absolute(8.0, WHITE_KEY_H - 24.0),
            );
        }
        board = board.child(key);
    }
    board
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

fn view(s: &State, _: &mut Cx<State>) -> El {
    let t = tok::theme(true);
    let controls = row()
        .gap(8.0)
        .center_y()
        .child(text("myPiano").font(type_::TITLE).color(t.text))
        .child(
            text(format!("{:.2} s", s.time))
                .font(type_::LABEL)
                .color(t.text_secondary),
        )
        .child(button("step", "+0,25 s", |s| s.time += 0.25))
        .child(button("reset", "Zurück", |s| s.time = 0.0))
        .child(button("names", "Notennamen", |s| {
            s.show_note_names = !s.show_note_names
        }));
    col()
        .w_full()
        .h_full()
        .center()
        .gap(12.0)
        .fill(t.bg)
        .child(controls)
        .child(note_roll(s))
        .child(keyboard(s))
}

fn main() {
    rune::run(AppSpec::<State> {
        scenes: &[("later", |s| s.time = 2.0)],
        ..AppSpec::new("myPiano", (960.0, 700.0), initial_state, view)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_layout_matches_a_real_piano() {
        assert_eq!(white_index(60), 0); // C4
        assert_eq!(white_index(72), 7); // C5
        assert!(is_black(61) && !is_black(64) && !is_black(65));
        assert!(key_x(61) > key_x(60) && key_x(61) < key_x(62));
    }

    #[test]
    fn a_note_lights_its_key_while_it_sounds() {
        let mut s = initial_state();
        s.time = 0.6;
        assert!(is_sounding(&s, 60));
        assert!(!is_sounding(&s, 62));
    }
}
