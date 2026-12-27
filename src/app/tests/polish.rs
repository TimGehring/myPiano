//! Schritt 16 (Feinschliff Teil 1): Lautstärke pro Stimme, Akkord-Markierungen, Menü „Aa“.

use super::hands::{PIANO_SOLO, piano_runtime};
use super::*;

use crate::hands::HandMode;

/// Breit wie schmal: Den Regler hat nur die Zeile unter der Maus, damit die Namen voll lesbar
/// bleiben. Sonst steht neben dem Lautsprecher der Wert, wenn er nicht 100 % ist (stumm: nur
/// das Symbol).
#[test]
fn the_volume_slider_shows_on_hover_and_the_value_otherwise() {
    let mut rt = runtime();
    let check = |rt: &mut Runtime<State>| {
        assert!(rt.find("volume-0").is_none() && rt.find("volume-2").is_none());
        assert!(rt.find("volume-value-0").is_none(), "100 %: kein Wert");
        assert_eq!(
            element(rt, "volume-value-2").text.as_deref(),
            Some("50 %"),
            "nicht sichtbar: 50 %"
        );
        change(rt, |s| s.hover_voice(2, true));
        assert!(rt.find("volume-2").is_some());
        assert!(rt.find("volume-value-2").is_none(), "Regler statt Wert");
        assert!(rt.find("volume-0").is_none());
        change(rt, |s| s.hover_voice(2, false));
        assert!(rt.find("volume-2").is_none());
    };
    check(&mut rt);
    change(&mut rt, |s| s.toggle_audible(3));
    assert!(rt.find("volume-value-3").is_none(), "stumm: nur das Symbol");
    change(&mut rt, |s| s.toggle_audible(3));
    rt.set_viewport(NARROW, 1.0);
    rt.frame(0.0);
    let w = NARROW.0;
    change(&mut rt, move |s| s.toggle_sidebar(w));
    assert!(rt.find("voice-0").is_some(), "Seitenleiste offen");
    check(&mut rt);
}

/// Regler und Lautsprecher: Der Regler stellt den Gain, der Lautsprecher schaltet stumm und
/// merkt sich den Wert; über den Regler wird die Stimme wieder hörbar.
#[test]
fn volume_slider_and_speaker_work_together() {
    let mut rt = window_runtime();
    let audio = gain_clock();
    rt.state.install_clock(Ok(audio.clone()));
    audio.gains.lock().unwrap().clear();
    change(&mut rt, |s| s.set_voice_volume(0, 40.0));
    assert_eq!(rt.state.mix[0].volume_pct, 40);
    click(&mut rt, "hear-0");
    assert!(!rt.state.mix[0].sounds());
    assert_eq!(rt.state.mix[0].volume_pct, 40, "gemerkt");
    click(&mut rt, "hear-0");
    change(&mut rt, |s| s.toggle_audible(0));
    change(&mut rt, |s| s.set_voice_volume(0, 65.0));
    assert_eq!(
        *audio.gains.lock().unwrap(),
        [(0, 0.4), (0, 0.0), (0, 0.4), (0, 0.0), (0, 0.65)]
    );
    // Der Zähler „hörbar“ zählt nur, was klingt; ein Preset bleibt trotz Regler gewählt.
    change(&mut rt, |s| s.set_voice_volume(1, 0.0));
    assert_eq!(
        element(&rt, "voice-counts").text.as_deref(),
        Some((crate::i18n::DE.voices.counts)(1, 3).as_str())
    );
    change(&mut rt, |s| {
        s.apply_preset(Preset::Melody);
        s.set_voice_volume(1, 20.0);
    });
    assert_eq!(
        element(&rt, "preset-melody").fill,
        crate::style::rgb(style::SURFACE_2),
        "gewählt"
    );
}

/// Am MIDI-Ausgang geht die Lautstärke über dieselbe Uhr (dort als CC7, Test im Kern):
/// Beim Umschalten bekommt die neue Uhr alle Stimmen, die nicht mit 100 % spielen.
#[test]
fn volumes_follow_to_a_midi_output() {
    let dir = TempDir::new("volume-midi");
    font_dir(&dir, &[("volume-gm.sf2", PIANO_GM)]);
    fake_port("Modul V");
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    change(&mut rt, |s| s.set_voice_volume(0, 30.0));
    publish_devices(&mut rt, &[], false, &["Modul V"]);
    rt.update(|s, tx| ui::pick_device_menu(s, "out:0", tx));
    wait_loaded(&mut rt);
    let midi = fake_midi_clock("Modul V");
    assert_eq!(
        *midi.gains.lock().unwrap(),
        [(0, 0.3), (1, 0.5), (2, 0.5), (3, 0.5)]
    );
    change(&mut rt, |s| s.set_voice_volume(2, 80.0));
    assert_eq!(midi.gains.lock().unwrap().last(), Some(&(2, 0.8)));
}

/// Lautstärken werden pro Song gespeichert und beim nächsten Öffnen wieder gesendet.
#[test]
fn volumes_are_saved_per_song() {
    let dir = TempDir::new("volume-save");
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &song);
    change(&mut rt, |s| {
        s.set_voice_volume(0, 35.0);
        s.set_voice_volume(2, 90.0);
        s.toggle_audible(2);
    });
    let mix = rt.state.mix.clone();
    let mut rt = restart(rt, &dir);
    let text = saved_text(&dir);
    assert!(text.contains(r#""volume": 35"#), "{text}");
    assert!(text.contains(r#""volume": 90"#), "{text}");
    open(&mut rt, &song);
    assert_eq!(rt.state.mix, mix);
    assert_eq!(rt.state.mix[2].volume_pct, 90);
    assert!(!rt.state.mix[2].audible);
}

/// Bibliothek vor Schritt 16 (nur an/aus) mit Übemodus „Rechte Hand“: an/aus bleibt, die
/// mitspielende linke Hand spielt mit 50 %, die rechte mit 100 %.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn an_old_entry_gets_standard_volumes() {
    let dir = TempDir::new("volume-migrate");
    let song = copy_song(&dir, PIANO_SOLO, "Alt.mid");
    let key = library_file::song_key(&std::fs::read(&song).unwrap());
    let old = format!(
        r#"{{ "schema": 1, "globals": {{ "note_names": true }},
              "songs": [ {{ "key": "{}", "path": "{}", "title": "Alt", "duration_s": 86.5,
                          "last_opened": 1797600000, "recent": true, "speed_pct": 80,
                          "hands": "right",
                          "voices": [
                            {{ "track": 0, "channel": 0, "hand": "right", "visible": true,
                               "audible": false }},
                            {{ "track": 0, "channel": 0, "hand": "left", "visible": true,
                               "audible": true }} ] }} ] }}"#,
        key.as_str(),
        song.display()
    );
    std::fs::write(dir.store().file(), old).unwrap();
    let mut rt = runtime_with(&dir);
    open(&mut rt, &song);
    let s = &rt.state;
    assert_eq!(s.hand_mode, HandMode::Right);
    let hands = s.song.hands.unwrap();
    assert_eq!(
        s.mix[hands.right],
        VoiceMix {
            audible: false,
            ..VoiceMix::SHOWN
        },
        "stumm bleibt stumm"
    );
    assert_eq!(s.mix[hands.left], VoiceMix::ACCOMPANYING);
}

/// Markierungen: an jedem Wechsel der geglätteten Akkord-Zeitleiste (im gemounteten
/// Ausschnitt) eine Linie, Etikett mit
/// dem Namen am linken Rand, Unterkante auf der Linie; Abstände wie die Zeiten (auch nach
/// dem Tempowechsel bei 4 s in test.mid), Wechsel auf Schlägen.
#[test]
fn chord_marks_sit_at_the_chord_changes() {
    let mut rt = runtime();
    let s = &rt.state;
    let spans = s.chords.spans.clone();
    assert!(spans.len() >= 3);
    assert!(
        spans.iter().any(|sp| sp.start > 4.0),
        "auch nach dem Tempowechsel"
    );
    let pps = s.timeline.px_per_s;
    let marks = s.chords.marks(f64::from(style::CHORD_MARK_GAP / pps));
    assert_eq!(marks.len(), spans.len());
    let beats: Vec<f64> = s.song.beats.iter().map(|b| b.time_s).collect();
    // Gemountet ist nur der Ausschnitt um die Position (Schritt 17); er reicht über 4 s.
    let window = roll_window(&rt);
    assert!(window.mounts(4.5, 4.5));
    for (i, mark) in marks.iter().enumerate() {
        assert_eq!(mark.time, spans[i].start);
        assert!(
            beats.iter().any(|&b| (b - mark.time).abs() < 1e-9),
            "Wechsel auf einem Schlag: {}",
            mark.time
        );
        if !window.mounts(mark.time, mark.time) {
            assert!(
                rt.find(&format!("chord-line-{i}")).is_none(),
                "weit weg: nicht im Baum"
            );
            continue;
        }
        let line = rect(&rt, &format!("chord-line-{i}"));
        let first = rect(&rt, "chord-line-0");
        let expected = (mark.time - marks[0].time) as f32 * pps;
        assert!(
            ((first[1] - line[1]) - expected).abs() < 0.5,
            "Linie {i}: {} statt {expected}",
            first[1] - line[1]
        );
        if mark.labeled {
            let label = element(&rt, &format!("chord-label-{i}"));
            let r = rect(&rt, &format!("chord-label-{i}"));
            assert!((r[1] + r[3] - line[1]).abs() < 0.5, "Etikett auf der Linie");
            assert!(r[0] - rect(&rt, "roll")[0] <= 4.5, "am linken Rand");
            let text = rt
                .elements()
                .into_iter()
                .filter(|e| e.text.as_deref() == Some(&*mark.name))
                .count();
            assert!(text >= 1, "{:?} ohne Text {}", label.key, mark.name);
        }
    }
    // Aus im Menü „Aa“: keine Markierungen.
    change(&mut rt, |s| ui::pick_view_menu(s, "chord-marks"));
    assert!(rt.find("chord-line-0").is_none());
    assert!(rt.find("chord-label-0").is_none());
}

/// „Aa“ öffnet ein Menü mit Notennamen und Akkorden in der Roll; beide global gespeichert.
#[test]
fn the_aa_menu_switches_labels_and_saves_them_globally() {
    let dir = TempDir::new("view-menu");
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &song);
    click(&mut rt, "view-menu");
    let menu = rt.popup_menu().expect("Menü offen").clone();
    assert!(menu.find("note-names").unwrap().is_checked());
    assert!(menu.find("chord-marks").unwrap().is_checked());
    rt.resolve_popup(Some("chord-marks")).unwrap();
    rt.frame(0.0);
    assert!(!rt.state.show_chord_marks && rt.state.show_note_names);
    click(&mut rt, "view-menu");
    rt.resolve_popup(Some("note-names")).unwrap();
    rt.frame(0.0);
    assert!(!rt.state.show_note_names);
    let rt = restart(rt, &dir);
    assert!(saved_text(&dir).contains(r#""chord_marks": false"#));
    assert!(!rt.state.show_chord_marks && !rt.state.show_note_names);
}

/// Mit Akkord-Markierungen und Lautstärken: kein View-Rebuild während der Wiedergabe, auch
/// über Abschnittsgrenzen; die Markierungen wechseln mit dem Ausschnitt.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn chord_marks_never_rebuild_the_view() {
    let mut rt = piano_runtime();
    change(&mut rt, |s| {
        s.show_chord_marks = true;
        s.set_voice_volume(0, 60.0);
        s.toggle_play();
    });
    assert!(rt.find("chord-line-0").is_some());
    let before = mounted(&rt, "chord-line-");
    rt.frame(1.0 / 120.0);
    let changes = frames_without_rebuild(&mut rt, 120 * 12, 1.0 / 120.0);
    assert!(changes >= 1, "über eine Abschnittsgrenze");
    let after = mounted(&rt, "chord-line-");
    assert!(
        !after.is_empty() && after != before,
        "{before:?} → {after:?}"
    );
}

// ─────────── Teil 2: Tonart und Schreibweise ───────────

/// test.mid hat keine Tonart: geschätzt C-Dur, mit „?“ und Tooltip; neutrale Schreibweise.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn an_estimated_key_shows_with_a_question_mark_and_a_tooltip() {
    let mut rt = runtime();
    assert_eq!(element(&rt, "song-key").text.as_deref(), Some(" · C-Dur?"));
    let r = rect(&rt, "song-key");
    rt.pointer_move(r[0] + r[2] * 0.5, r[1] + r[3] * 0.5);
    rt.frame(0.0);
    rt.frame(style::HINT_DELAY_S + 0.05);
    rt.frame(0.0);
    assert!(
        rt.find("hint-song-key").is_some(),
        "Tooltip „Aus den Noten geschätzt“"
    );

    // Das Piano-Solo: B-Dur geschätzt, b-Schreibweise auf den Balken und in den Akkorden.
    let rt = piano_runtime();
    assert_eq!(element(&rt, "song-key").text.as_deref(), Some(" · B-Dur?"));
    let names: std::collections::BTreeSet<&str> = rt.state.notes.iter().map(|n| n.name).collect();
    assert!(
        names.contains("Es") && names.contains("As") && names.contains("Des"),
        "{names:?}"
    );
    assert!(!names.iter().any(|n| n.contains('#')), "{names:?}");
    assert!(rt.state.chords.spans.iter().all(|s| !s.name.contains('#')));
}

/// Eine Datei mit Tonart (E-Dur): ohne „?“, ohne Tooltip, Kreuz-Schreibweise auf den Balken.
#[test]
fn a_key_from_the_file_spells_with_sharps() {
    use midly::num::{u4, u7, u28};
    use midly::{
        Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind,
    };
    let ev = |delta: u32, kind| TrackEvent {
        delta: u28::new(delta),
        kind,
    };
    let note = |key: u8, vel: u8| TrackEventKind::Midi {
        channel: u4::new(0),
        message: MidiMessage::NoteOn {
            key: u7::new(key),
            vel: u7::new(vel),
        },
    };
    let mut smf = Smf::new(Header::new(Format::Parallel, Timing::Metrical(480.into())));
    let mut track = vec![ev(
        0,
        TrackEventKind::Meta(MetaMessage::KeySignature(4, false)),
    )];
    for key in [64u8, 66, 68, 69, 71, 73, 75, 76] {
        track.push(ev(0, note(key, 90)));
        track.push(ev(480, note(key, 0)));
    }
    smf.tracks.push(track);
    let dir = TempDir::new("key-file");
    let path = dir.0.join("E-Dur.mid");
    let mut bytes = Vec::new();
    smf.write_std(&mut bytes).unwrap();
    std::fs::write(&path, bytes).unwrap();

    let mut rt = runtime();
    rt.update(|s, _| s.open_song(&path));
    rt.frame(0.0);
    assert_eq!(element(&rt, "song-key").text.as_deref(), Some(" · E-Dur"));
    let names: Vec<&str> = rt.state.notes.iter().map(|n| n.name).collect();
    assert_eq!(names, ["E", "F#", "G#", "A", "H", "C#", "D#", "E"]);
    let r = rect(&rt, "song-key");
    rt.pointer_move(r[0] + r[2] * 0.5, r[1] + r[3] * 0.5);
    rt.frame(0.0);
    rt.frame(style::HINT_DELAY_S + 0.05);
    rt.frame(0.0);
    assert!(
        rt.find("hint-song-key").is_none(),
        "aus der Datei: kein Tooltip"
    );
}

/// Tonnamen im Menü „Aa“: Englisch benennt Notenbalken, Akkorde und Tonart sofort um (ohne
/// neue Erkennung), global gespeichert. Ohne Wahl folgen sie der Sprache (in Tests deutsch)
/// und die Datei hat `null`.
#[test]
fn the_aa_menu_switches_note_naming_live_and_saves_it() {
    use crate::theory::NoteNaming::{self, English, German};
    let dir = TempDir::new("note-naming");
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &song);
    let names_match = |s: &State, naming: NoteNaming| {
        s.notes
            .iter()
            .all(|n| n.name == s.song.note_name(&s.song.notes[n.index], naming))
    };
    assert_eq!(rt.state.note_naming(), German);
    assert!(names_match(&rt.state, German));
    let spans = rt.state.chords.spans.len();
    assert!(spans > 0);
    click(&mut rt, "view-menu");
    let menu = rt.popup_menu().expect("Menü offen").clone();
    assert!(
        menu.find("naming-auto").unwrap().is_checked(),
        "ohne Wahl: wie Sprache"
    );
    assert!(!menu.find("naming-german").unwrap().is_checked());
    assert!(!menu.find("naming-english").unwrap().is_checked());
    rt.resolve_popup(Some("naming-english")).unwrap();
    rt.frame(0.0);
    let s = &rt.state;
    assert_eq!(s.note_naming(), English);
    assert!(names_match(s, English));
    assert!(
        s.notes
            .iter()
            .any(|n| n.name != s.song.note_name(&s.song.notes[n.index], German)),
        "test.mid hat Töne, die englisch anders heißen (H → B)"
    );
    assert_eq!(
        *s.chords,
        s.song.chords(English),
        "dieselben Spannen, englisch"
    );
    assert_eq!(s.chords.spans.len(), spans);
    assert!(
        rt.elements().iter().any(|e| e
            .text
            .as_deref()
            .is_some_and(|t| t.contains(" major") || t.contains(" minor"))),
        "Tonart englisch"
    );
    let rt = restart(rt, &dir);
    assert!(saved_text(&dir).contains(r#""note_naming": "english""#));
    assert_eq!(rt.state.note_naming_choice, Some(English));
    let mut rt = rt;
    open(&mut rt, &song);
    assert!(
        names_match(&rt.state, English),
        "nach dem Neustart englisch"
    );
    assert_eq!(*rt.state.chords, rt.state.song.chords(English));
    click(&mut rt, "view-menu");
    rt.resolve_popup(Some("naming-german")).unwrap();
    rt.frame(0.0);
    assert!(names_match(&rt.state, German));
    assert_eq!(*rt.state.chords, rt.state.song.chords(German));
}

/// Eine Bibliothek ohne Wahl speichert `null` und folgt der Sprache (in Tests deutsch).
#[test]
fn without_a_choice_note_naming_is_german_and_saved_as_null() {
    let dir = TempDir::new("note-naming-default");
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &song);
    change(&mut rt, |s| s.show_chord_marks = false);
    let rt = restart(rt, &dir);
    assert!(saved_text(&dir).contains(r#""note_naming": null"#));
    assert_eq!(rt.state.note_naming_choice, None);
    assert_eq!(rt.state.note_naming(), crate::theory::NoteNaming::German);
}
