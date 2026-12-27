use super::*;

use crate::hands::{Hand, HandMode};

/// Eine Klavierstimme (Electric Piano, Spur 0, Kanal 1): wird automatisch geteilt.
pub(super) const PIANO_SOLO: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/midi/bohemian rhapsody piano solo.mid"
);

pub(super) fn piano_runtime() -> Runtime<State> {
    let state = State::new(load_song(PIANO_SOLO), "solo".into(), true);
    let mut rt = Runtime::new(state, ui::view, WIDE, Env::new(true, 1.0));
    rt.poll = Some(poll);
    rt.hooks.on_key_capture = Some(on_key_capture);
    rt.on_key = Some(on_key);
    rt.frame(0.0);
    rt
}

fn hand_notes(s: &State, hand: Hand) -> usize {
    let v = s.song.hands.unwrap().voice(hand);
    s.song.voices[v].note_count
}

/// Ohne Hände (test.mid hat kein Klavier) gibt es keinen Übemodus.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn only_songs_with_hands_offer_the_practice_mode() {
    let rt = runtime();
    assert!(rt.state.song.hands.is_none());
    assert!(rt.find("hand-modes").is_none());
    let rt = piano_runtime();
    assert!(rt.find("hand-modes").is_some());
    assert!(rt.find("hands-both").is_some());
    assert!(
        rt.find("hand-split-value").is_some(),
        "automatisch geteilt: Trennpunkt"
    );
    assert!(rt.find("hand-split-auto").is_none(), "schon automatisch");
}

/// „Rechte Hand“: links blass, sichtbar und hörbar (die App spielt sie); Warte-Plan und
/// Feedback nur für rechts. „Beide“: wieder alles.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn practicing_the_right_hand_fades_the_left_and_waits_only_for_the_right() {
    let mut rt = piano_runtime();
    let (right, left) = {
        let h = rt.state.song.hands.unwrap();
        (h.right, h.left)
    };
    // Links vorher stumm: Der Übemodus schaltet sie hörbar.
    change(&mut rt, move |s| s.toggle_audible(left));
    assert!(!rt.state.mix[left].audible);
    click(&mut rt, "hands-right");
    let s = &rt.state;
    assert_eq!(s.hand_mode, HandMode::Right);
    assert_eq!(
        s.mix[left],
        VoiceMix::ACCOMPANYING,
        "die App spielt links mit 50 %"
    );
    assert!(s.mix[right].visible);
    assert_eq!(s.timeline.onsets.len(), hand_notes(s, Hand::Right));
    let right_keys: Vec<(f64, u8)> = s
        .song
        .notes
        .iter()
        .filter(|n| n.voice == right)
        .map(|n| (n.start_s, n.midi))
        .collect();
    let plan = s.timeline.wait_plan();
    let planned: usize = plan.gates.iter().map(|g| g.keys.iter().count()).sum();
    assert!(planned <= right_keys.len() && !plan.is_empty());
    for g in &plan.gates {
        for k in g.keys.iter() {
            assert!(
                right_keys
                    .iter()
                    .any(|&(t, m)| m == k && (t - g.time).abs() < 0.06),
                "Haltepunkt {:.2} s, Taste {k}: keine Note der rechten Hand",
                g.time
            );
        }
    }
    // Eine Note der linken Hand gilt nicht als richtig.
    let l = s.song.notes.iter().find(|n| n.voice == left).unwrap();
    let r_at_l = right_keys
        .iter()
        .any(|&(t, m)| m == l.midi && (t - l.start_s).abs() <= practice::window(1.0));
    assert_eq!(
        practice::judge(&s.timeline.onsets, l.start_s, l.midi, practice::window(1.0)),
        r_at_l
    );
    // Roll: links blass, rechts nicht.
    assert!(
        s.notes
            .iter()
            .filter(|n| n.voice == left)
            .all(|n| n.look.faded)
    );
    assert!(
        s.notes
            .iter()
            .filter(|n| n.voice == right)
            .all(|n| !n.look.faded)
    );
    assert!(
        s.notes.iter().all(|n| n.look.slot == s.notes[0].look.slot),
        "beide Hände teilen die Farbe"
    );
    assert!(rt.find("hands-right").is_some());

    click(&mut rt, "hands-both");
    let s = &rt.state;
    assert_eq!(s.hand_mode, HandMode::Both);
    assert_eq!(s.timeline.onsets.len(), s.song.notes.len());
    assert!(s.notes.iter().all(|n| !n.look.faded));
}

/// −/+ am Trennpunkt: von der Automatik aus der passende Punkt ± 1, die Noten wechseln die
/// Hand, die Stimmen bleiben; „Auto“ setzt zurück.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn the_split_point_buttons_correct_the_split() {
    let mut rt = piano_runtime();
    let auto = rt.state.song.clone();
    let suggested = crate::hands::suggest_split(&auto).unwrap();
    click(&mut rt, "hand-split-up");
    assert_eq!(rt.state.hand_split(), Some(suggested + 1));
    let s = &rt.state;
    assert_eq!(s.song.voices.len(), auto.voices.len());
    let right = s.song.hands.unwrap().right;
    assert!(
        s.song
            .notes
            .iter()
            .all(|n| (n.voice == right) == (n.midi > suggested))
    );
    assert_eq!(
        hand_notes(s, Hand::Right) + hand_notes(s, Hand::Left),
        auto.notes.len()
    );
    click(&mut rt, "hand-split-down");
    click(&mut rt, "hand-split-down");
    assert_eq!(rt.state.hand_split(), Some(suggested - 1));
    click(&mut rt, "hand-split-auto");
    assert_eq!(rt.state.hand_split(), None);
    assert_eq!(*rt.state.song, *auto);
}

/// Übemodus, Trennpunkt und die Hände einzeln sind nach einem Neustart wieder da.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn hand_settings_are_saved_per_song() {
    let dir = TempDir::new("hands-save");
    let song = copy_song(&dir, PIANO_SOLO, "Solo.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &song);
    change(&mut rt, |s| {
        s.set_hand_mode(HandMode::Left);
        s.set_hand_split(Some(57));
        let right = s.song.hands.unwrap().right;
        s.toggle_audible(right);
    });
    let mix = rt.state.mix.clone();
    let mut rt = restart(rt, &dir);
    let text = saved_text(&dir);
    assert!(text.contains(r#""hands": "left""#), "{text}");
    assert!(text.contains(r#""hand_split": 57"#), "{text}");
    assert!(text.contains(r#""hand": "right""#), "{text}");
    open(&mut rt, &song);
    let s = &rt.state;
    assert_eq!(s.hand_mode, HandMode::Left);
    assert_eq!(s.hand_split(), Some(57));
    assert_eq!(s.mix, mix);
    assert!(rt.find("hand-split-auto").is_some());
}

/// Bibliothek von vor Schritt 13: ein Eintrag für die ganze Klavierstimme (ohne `hand`) gilt
/// für beide Hände; beim nächsten Speichern stehen die Hände einzeln drin.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn an_old_library_entry_is_migrated_to_both_hands() {
    let dir = TempDir::new("hands-migrate");
    let song = copy_song(&dir, PIANO_SOLO, "Alt.mid");
    let key = library_file::song_key(&std::fs::read(&song).unwrap());
    let old = format!(
        r#"{{ "schema": 1, "globals": {{ "note_names": true }},
              "songs": [ {{ "key": "{}", "path": "{}", "title": "Alt", "duration_s": 86.5,
                          "last_opened": 1797600000, "recent": true, "speed_pct": 80,
                          "voices": [ {{ "track": 0, "channel": 0, "visible": false,
                                         "audible": true }} ] }} ] }}"#,
        key.as_str(),
        song.display()
    );
    std::fs::write(dir.store().file(), old).unwrap();
    let mut rt = runtime_with(&dir);
    open(&mut rt, &song);
    let s = &rt.state;
    assert_eq!(s.speed_pct, 80.0);
    assert_eq!(s.hand_mode, HandMode::Both);
    assert_eq!(
        s.mix,
        [VoiceMix::HEARD, VoiceMix::HEARD],
        "beide Hände wie früher"
    );

    rt.state.save_now();
    let text = saved_text(&dir);
    assert!(text.contains(r#""hand": "right""#), "{text}");
    assert!(text.contains(r#""hand": "left""#), "{text}");
}

/// Im Fenster: Ein neuer Trennpunkt startet den Ton mit dem neu geteilten Song; der alte
/// spielt, bis der neue läuft, dann geht es an derselben Stelle weiter.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn a_new_split_point_restarts_the_sound_without_a_jump() {
    let dir = TempDir::new("hands-sound");
    font_dir(&dir, &[("hands.sf2", PIANO_GM)]);
    let song = copy_song(&dir, PIANO_SOLO, "Solo.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    let old = fake_clock("hands.sf2");
    rt.state.seek(10.0);
    rt.state.toggle_play();
    old.set_time(0.0);
    old.set_time(1.0);
    rt.frame(0.0);
    let before = rt.state.clock.position();
    assert!((before - 11.0).abs() < 1e-6, "{before}");

    // Ohne Frame danach: Das Ergebnis holt erst `poll` ab, bis dahin spielt der alte.
    rt.update(|s, _| s.nudge_hand_split(1));
    assert!(rt.state.audio_load.is_some(), "neuer Stream lädt");
    assert!(old.is_playing(), "der alte spielt weiter");
    wait_loaded(&mut rt);
    let new = fake_clock("hands.sf2");
    assert!(!Arc::ptr_eq(&old, &new));
    assert!(!old.is_playing());
    assert!(new.is_playing());
    assert!((new.position() - before).abs() < 1e-6, "{}", new.position());
}
