//! Sprache der Oberfläche (i18n Phase c): Menü „Aa“, Systemsprache, Tonnamen „wie Sprache“,
//! Umschalten ohne Neustart, Speichern.

use super::*;
use crate::i18n::check::german_leftover;
use crate::lang::Lang::{self, English, German};
use crate::theory::NoteNaming;

/// Wie [`runtime_with`], aber mit einer anderen Systemsprache (die sonst nur `main` bestimmt).
fn runtime_in(dir: &TempDir, system: Lang) -> Runtime<State> {
    let mut s = State::start_screen_state(true);
    s.system_lang = system;
    let loaded = dir.store().load();
    s.attach_library(loaded.library, Some(Box::new(dir.store())), None);
    let mut rt = Runtime::new(s, ui::view, WIDE, Env::new(true, 1.0));
    rt.poll = Some(poll);
    rt.hooks.on_key_capture = Some(on_key_capture);
    rt.on_key = Some(on_key);
    rt.frame(0.0);
    rt
}

fn texts(rt: &Runtime<State>) -> Vec<String> {
    rt.elements()
        .iter()
        .filter_map(|e| e.text.clone())
        .collect()
}

fn pick(rt: &mut Runtime<State>, id: &str) {
    click(rt, "view-menu");
    rt.resolve_popup(Some(id)).unwrap();
    rt.frame(0.0);
}

/// Stimmennamen, wie der Kern sie in `lang` bildet.
fn voice_names_match(s: &State, lang: Lang) -> bool {
    let names: Vec<&str> = s.song.voices.iter().map(|v| v.name.as_str()).collect();
    names == crate::song::name_voices(&s.song.voices, lang)
}

/// Menü „Aa“ → Sprache: Die Oberfläche wechselt sofort, mit ihr Stimmennamen, Tonnamen (ohne
/// eigene Wahl) und die Sprache der Adapter. Gespeichert als `"ui_lang"`; „Wie System“ setzt
/// `null` zurück.
#[test]
fn the_aa_menu_switches_the_language_live_and_saves_it() {
    let dir = TempDir::new("ui-lang");
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &song);
    assert_eq!(rt.state.lang(), German, "Tests: Systemsprache deutsch");
    assert!(
        texts(&rt)
            .iter()
            .any(|t| t == crate::i18n::DE.voices.heading)
    );
    click(&mut rt, "view-menu");
    let menu = rt.popup_menu().expect("Menü offen").clone();
    assert!(menu.find("lang-system").unwrap().is_checked());
    assert!(menu.find("naming-auto").unwrap().is_checked());
    rt.resolve_popup(Some("lang-english")).unwrap();
    rt.frame(0.0);
    let s = &rt.state;
    assert_eq!(s.lang(), English);
    assert_eq!(crate::i18n::current_lang(), English, "auch für Adapter");
    assert_eq!(
        s.note_naming(),
        NoteNaming::English,
        "Tonnamen folgen der Sprache"
    );
    assert_eq!(*s.chords, s.song.chords(NoteNaming::English));
    assert!(voice_names_match(s, English));
    let shown = texts(&rt);
    assert!(shown.iter().any(|t| t == crate::i18n::EN.voices.heading));
    assert!(!shown.iter().any(|t| t == crate::i18n::DE.voices.heading));
    click(&mut rt, "view-menu");
    let menu = rt.popup_menu().expect("Menü offen").clone();
    assert!(menu.find("lang-english").unwrap().is_checked());
    assert_eq!(menu.find("lang-german").unwrap().title(), "Deutsch");
    rt.resolve_popup(None).unwrap();

    let mut rt = restart(rt, &dir);
    assert!(saved_text(&dir).contains(r#""ui_lang": "en""#));
    assert_eq!(rt.state.lang(), English);
    open(&mut rt, &song);
    assert!(
        voice_names_match(&rt.state, English),
        "neu geöffnet englisch"
    );

    pick(&mut rt, "lang-system");
    assert_eq!(rt.state.lang(), German);
    assert_eq!(rt.state.note_naming(), NoteNaming::German);
    assert!(voice_names_match(&rt.state, German));
    let rt = restart(rt, &dir);
    assert!(saved_text(&dir).contains(r#""ui_lang": null"#));
    assert_eq!(rt.state.ui_lang_choice, None);
}

/// Eigene Tonnamen bleiben beim Sprachwechsel; „Wie Sprache“ folgt ihr wieder.
#[test]
fn a_chosen_note_naming_survives_a_language_switch() {
    let dir = TempDir::new("ui-lang-naming");
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &song);
    pick(&mut rt, "naming-german");
    pick(&mut rt, "lang-english");
    assert_eq!(rt.state.note_naming(), NoteNaming::German);
    assert_eq!(*rt.state.chords, rt.state.song.chords(NoteNaming::German));
    pick(&mut rt, "naming-auto");
    assert_eq!(rt.state.note_naming(), NoteNaming::English);
    assert_eq!(*rt.state.chords, rt.state.song.chords(NoteNaming::English));
}

/// Ohne Wahl gilt die Systemsprache, und die Tonnamen folgen ihr. Gespeichert wird `null`.
#[test]
fn without_a_choice_the_system_language_applies() {
    let dir = TempDir::new("ui-lang-system");
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = runtime_in(&dir, English);
    open(&mut rt, &song);
    let s = &rt.state;
    assert_eq!((s.lang(), s.ui_lang_choice), (English, None));
    assert_eq!(s.note_naming(), NoteNaming::English);
    assert!(voice_names_match(s, English));
    assert!(
        texts(&rt)
            .iter()
            .any(|t| t == crate::i18n::EN.voices.heading)
    );
    change(&mut rt, |s| s.show_chord_marks = false);
    let rt = restart(rt, &dir);
    assert!(saved_text(&dir).contains(r#""ui_lang": null"#));
    assert!(saved_text(&dir).contains(r#""note_naming": null"#));
    drop(rt);
    // Eine gespeicherte Wahl gilt vor der Systemsprache.
    let mut rt = runtime_in(&dir, English);
    pick(&mut rt, "lang-german");
    let rt = {
        rt.state.save_now();
        drop(rt);
        runtime_in(&dir, English)
    };
    assert_eq!(rt.state.lang(), German);
    assert_eq!(rt.state.note_naming(), NoteNaming::German);
}

/// Phase d: Auf Englisch zeigt keine Scene einen deutschen Text, in keiner Fenstergröße und
/// auch nicht in Labels (Tooltips, Bedienhilfen).
#[test]
fn english_scenes_show_no_german() {
    let mut found = Vec::new();
    for (name, scene) in crate::app::scenes::SCENES {
        for size in [WIDE, NARROW, (1194.0, 834.0)] {
            crate::i18n::set_current(English);
            let mut s = test_state();
            s.set_ui_lang(Some(English));
            scene(&mut s);
            let mut rt = Runtime::new(s, ui::view, size, Env::new(true, 1.0));
            rt.poll = Some(poll);
            rt.frame(0.0);
            rt.frame(0.1);
            for e in rt.elements() {
                for text in [&e.text, &e.label, &e.accessible_name]
                    .into_iter()
                    .flatten()
                {
                    if let Some(why) = german_leftover(text) {
                        found.push(format!("{name} {size:?}: {why} in „{text}“"));
                    }
                }
            }
        }
    }
    found.sort();
    found.dedup();
    assert!(found.is_empty(), "deutsche Reste:\n{}", found.join("\n"));
}
