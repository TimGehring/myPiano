//! Trennpunkt pro Abschnitt und Hand einzelner Noten (Schritt 18,
//! [[0022-trennpunkt-pro-abschnitt]]).

use super::hands::{PIANO_SOLO, piano_runtime};
use super::*;

use crate::hands::{Hand, begins_in};
use crate::playback::LoopSpan;

/// Loop über die Takte um `t0`–`t1`, eingeschaltet.
fn loop_over(rt: &mut Runtime<State>, t0: f64, t1: f64) -> LoopSpan {
    let span = rt.state.bars.span_around(t0, t1).unwrap();
    change(rt, move |s| s.set_loop(Some(span), true));
    span
}

fn hand_of(song: &song::Song, i: usize) -> Hand {
    if song.notes[i].voice == song.hands.unwrap().right {
        Hand::Right
    } else {
        Hand::Left
    }
}

/// Indizes in `Song::notes`, deren Hand sich zwischen `a` und `b` unterscheidet.
fn changed(a: &song::Song, b: &song::Song) -> Vec<usize> {
    (0..a.notes.len())
        .filter(|&i| a.notes[i].voice != b.notes[i].voice)
        .collect()
}

fn text_of(rt: &Runtime<State>, key: &str) -> String {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .and_then(|e| e.label.or(e.text))
        .unwrap_or_default()
}

/// Mit Loop wirken − / + nur auf seine Takte; „Zurücksetzen“ bringt den Song zurück.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn with_a_loop_the_split_applies_only_to_the_loop() {
    let mut rt = piano_runtime();
    let auto = rt.state.song.clone();
    let span = loop_over(&mut rt, 20.0, 30.0);
    let (a, b) = rt.state.bars.bar_numbers(span);
    assert_eq!(
        text_of(&rt, "hand-split-scope"),
        format!("gilt für T. {a}–{b}")
    );
    assert!(
        rt.find("hand-split-reset").is_none(),
        "noch nichts geändert"
    );
    let suggested = crate::hands::suggest_split_in(&auto, span.start, span.end).unwrap();

    click(&mut rt, "hand-split-up");
    let s = &rt.state;
    assert_eq!(s.hand_split(), Some(suggested + 1));
    assert_eq!(s.global_hand_split(), None, "global bleibt automatisch");
    assert_eq!(
        text_of(&rt, "hand-split-value"),
        crate::theory::NoteNaming::German.note_label(suggested + 1),
        "angezeigt wird der Wert im Loop"
    );
    let right = s.song.hands.unwrap().right;
    for (i, n) in s.song.notes.iter().enumerate() {
        if n.voice != right && n.voice != s.song.hands.unwrap().left {
            continue;
        }
        if begins_in(n.start_s, span.start, span.end) {
            assert_eq!(n.voice == right, n.midi > suggested, "{n:?}");
        } else {
            assert_eq!(n.voice, auto.notes[i].voice, "außerhalb unverändert: {n:?}");
        }
    }
    assert!(rt.find("hand-split-reset").is_some());
    assert!(
        rt.find("hand-section-0").is_some(),
        "markiert auf der Leiste"
    );

    // Ohne Loop: wieder global, die Zeile nennt den eigenen Abschnitt.
    change(&mut rt, move |s| s.set_loop(Some(span), false));
    assert_eq!(rt.state.split_scope(), SplitScope::Global);
    assert_eq!(rt.state.hand_split(), None);
    assert_eq!(
        text_of(&rt, "hand-split-scope"),
        "gilt für den ganzen Song außer 1 Abschnitt"
    );
    assert!(rt.find("hand-split-reset").is_none());

    change(&mut rt, move |s| s.set_loop(Some(span), true));
    click(&mut rt, "hand-split-reset");
    assert_eq!(*rt.state.song, *auto);
    assert!(rt.find("hand-split-reset").is_none());
    assert!(rt.find("hand-section-0").is_none());
}

/// Loop ändern nach einer Korrektur: Die Anzeige gilt für den neuen Loop, die alte Korrektur
/// bleibt auf ihren Takten außerhalb, ein neuer Punkt überlagert sie im neuen Loop.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn changing_the_loop_after_an_override() {
    let mut rt = piano_runtime();
    let auto = rt.state.song.clone();
    let first = loop_over(&mut rt, 20.0, 30.0);
    change(&mut rt, |s| s.set_hand_split(Some(48)));
    let second = loop_over(&mut rt, 25.0, 40.0);
    assert!(second.start > first.start && second.start < first.end);
    let s = &rt.state;
    assert_eq!(
        s.hand_split(),
        None,
        "kein eigener Punkt genau über dem neuen Loop"
    );
    assert!(s.section_edited(), "ragt hinein: Zurücksetzen möglich");
    assert!(rt.find("hand-split-reset").is_some());

    change(&mut rt, |s| s.set_hand_split(Some(72)));
    let sections: Vec<(f64, f64, Option<u8>)> = rt
        .state
        .song
        .hand_edits
        .sections
        .iter()
        .map(|x| (x.start, x.end, x.split))
        .collect();
    assert_eq!(
        sections,
        [
            (first.start, second.start, Some(48)),
            (second.start, second.end, Some(72))
        ]
    );
    // Im neuen Loop zurücksetzen: der Rest des alten bleibt.
    click(&mut rt, "hand-split-reset");
    let s = &rt.state;
    assert_eq!(s.song.hand_edits.sections.len(), 1);
    for i in changed(&auto, &s.song) {
        assert!(begins_in(
            s.song.notes[i].start_s,
            first.start,
            second.start
        ));
    }
}

/// Mittelpunkt des Balkens der Roll-Note `i` im Fenster, aus der Geometrie der Roll (die
/// Rects der Items enthalten die Live-Verschiebung nicht).
fn note_point(rt: &Runtime<State>, i: usize) -> (f32, f32) {
    let s = &rt.state;
    let roll = rect(rt, "roll");
    let bar = rect(rt, &format!("note-{i}"));
    let n = &s.notes[i];
    let pps = s.timeline.px_per_s;
    let h = (n.duration * pps).max(4.0);
    let bottom = roll[1] + roll[3] - (n.start - s.clock.position() as f32) * pps;
    (bar[0] + bar[2] * 0.5, bottom - h * 0.5)
}

/// Eine gut treffbare Note der Klavierstimme kurz über der Klaviatur: lang genug, allein auf
/// ihrer Taste in der Nähe.
fn clickable_note(rt: &Runtime<State>) -> usize {
    let s = &rt.state;
    let pos = s.clock.position() as f32;
    let notes = &s.notes;
    (0..notes.len())
        .find(|&i| {
            let n = &notes[i];
            n.look.hand.is_some()
                && n.start > pos + 0.3
                && n.start < pos + 2.0
                && n.duration > 0.2
                && rt.find(&format!("note-{i}")).is_some()
                && !notes.iter().enumerate().any(|(j, m)| {
                    j != i
                        && m.midi.abs_diff(n.midi) <= 1
                        && m.start < n.start + n.duration + 0.1
                        && m.start + m.duration > n.start - 0.1
                })
        })
        .expect("eine freie Note")
}

/// Stufe 2: Bei Pause wechselt ein Klick auf eine Note ihre Hand (heller Rand), ein zweiter
/// nimmt es zurück. Während der Wiedergabe tut ein Klick nichts und baut die View nicht neu.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn clicking_a_note_while_paused_changes_its_hand() {
    let mut rt = piano_runtime();
    change(&mut rt, |s| s.seek(20.0));
    let auto = rt.state.song.clone();
    let roll_i = clickable_note(&rt);
    let i = rt.state.notes[roll_i].index;
    let (x, y) = note_point(&rt, roll_i);
    let before = hand_of(&auto, i);

    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
    let s = &rt.state;
    assert_eq!(changed(&auto, &s.song), [i], "genau diese Note");
    assert_eq!(hand_of(&s.song, i), before.other());
    let roll_note = s.notes.iter().find(|n| n.index == i).unwrap();
    assert!(roll_note.edited, "heller Rand");
    assert_eq!(roll_note.look.hand, Some(before.other()));
    // Kein leeres Bild: Die neue Roll steht an der Position, ihre Noten sind gemountet.
    assert_mounted_as_the_window_says(&rt);
    let offset = s.live.roll_offset.get()[1];
    assert!(
        (offset - 20.0 * s.timeline.px_per_s).abs() < 0.5,
        "{offset}"
    );

    // Zweiter Klick: zurück.
    let roll_i = s.notes.iter().position(|n| n.index == i).unwrap();
    let (x, y) = note_point(&rt, roll_i);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
    assert_eq!(*rt.state.song, *auto);

    // Während der Wiedergabe: nichts, kein Neubau.
    change(&mut rt, |s| s.toggle_play());
    let builds = rt.state.view_builds.get();
    let roll_i = rt.state.notes.iter().position(|n| n.index == i).unwrap();
    let (x, y) = note_point(&rt, roll_i);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
    assert_eq!(*rt.state.song, *auto);
    assert_eq!(rt.state.view_builds.get(), builds, "view lief");
}

/// Klick auf eine leere Stelle ändert nichts und baut die View nicht neu.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn clicking_beside_the_notes_changes_nothing() {
    let mut rt = piano_runtime();
    change(&mut rt, |s| s.seek(20.0));
    let auto = rt.state.song.clone();
    let roll = rect(&rt, "roll");
    let builds = rt.state.view_builds.get();
    // Ganz oben am linken Rand: die tiefste Taste weit in der Zukunft, dort spielt nichts.
    let (x, y) = (roll[0] + 1.0, roll[1] + 1.0);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
    assert_eq!(*rt.state.song, *auto);
    assert_eq!(rt.state.view_builds.get(), builds);
}

/// Abschnitte und Einzelnoten stehen in der Bibliothek und sind nach einem Neustart wieder da.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn section_splits_and_clicked_notes_are_saved_per_song() {
    let dir = TempDir::new("hand-sections-save");
    let song = copy_song(&dir, PIANO_SOLO, "Solo.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &song);
    let span = loop_over(&mut rt, 20.0, 30.0);
    change(&mut rt, |s| s.set_hand_split(Some(55)));
    let first_piano = {
        let s = &rt.state;
        s.notes.iter().position(|n| n.look.hand.is_some()).unwrap()
    };
    change(&mut rt, move |s| {
        s.toggle_note_hand(first_piano);
    });
    let saved_song = rt.state.song.clone();
    let mut rt = restart(rt, &dir);
    let text = saved_text(&dir);
    assert!(text.contains(r#""hand_sections""#), "{text}");
    assert!(text.contains(r#""split": 55"#), "{text}");
    assert!(text.contains(r#""hand_notes""#), "{text}");
    open(&mut rt, &song);
    let s = &rt.state;
    assert_eq!(s.song.hand_edits, saved_song.hand_edits);
    assert_eq!(s.song.notes, saved_song.notes, "dieselben Hände");
    assert_eq!(s.active_loop(), Some(span));
    assert_eq!(s.hand_split(), Some(55));
}

/// Bibliothek vor Schritt 18 (globaler Trennpunkt, keine Abschnitte): lädt wie bisher, ohne
/// Korrekturen, und schreibt keine leeren Felder.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn an_entry_without_section_splits_loads_unchanged() {
    let dir = TempDir::new("hand-sections-migrate");
    let song = copy_song(&dir, PIANO_SOLO, "Alt.mid");
    let key = library_file::song_key(&std::fs::read(&song).unwrap());
    let old = format!(
        r#"{{ "schema": 1, "globals": {{ "note_names": true }},
              "songs": [ {{ "key": "{}", "path": "{}", "title": "Alt", "duration_s": 86.5,
                          "last_opened": 1797600000, "recent": true, "speed_pct": 80,
                          "hand_split": 57, "voices": [] }} ] }}"#,
        key.as_str(),
        song.display()
    );
    std::fs::write(dir.store().file(), old).unwrap();
    let mut rt = runtime_with(&dir);
    open(&mut rt, &song);
    let s = &rt.state;
    assert_eq!(s.global_hand_split(), Some(57));
    assert!(s.song.hand_edits.is_empty());
    assert!(rt.find("hand-split-scope").is_none());
    rt.state.save_now();
    let text = saved_text(&dir);
    assert!(text.contains(r#""hand_split": 57"#), "{text}");
    assert!(
        !text.contains("hand_sections") && !text.contains("hand_notes"),
        "{text}"
    );
}

/// Im Fenster: Ein Trennpunkt im Loop startet den Ton mit dem neu geteilten Song an derselben
/// Stelle neu, wie der globale.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn a_section_split_restarts_the_sound_without_a_jump() {
    let dir = TempDir::new("hand-sections-sound");
    font_dir(&dir, &[("hands.sf2", PIANO_GM)]);
    let song = copy_song(&dir, PIANO_SOLO, "Solo.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    loop_over(&mut rt, 8.0, 16.0);
    let old = fake_clock("hands.sf2");
    rt.state.seek(10.0);
    rt.state.toggle_play();
    old.set_time(0.0);
    old.set_time(1.0);
    rt.frame(0.0);
    let before = rt.state.clock.position();

    rt.update(|s, _| s.nudge_hand_split(1));
    assert!(rt.state.audio_load.is_some(), "neuer Stream lädt");
    assert!(old.is_playing(), "der alte spielt weiter");
    wait_loaded(&mut rt);
    let new = fake_clock("hands.sf2");
    assert!(!Arc::ptr_eq(&old, &new));
    assert!(new.is_playing());
    assert!((new.position() - before).abs() < 1e-6, "{}", new.position());
    assert!(new.is_looping(), "der Loop geht mit");
}
