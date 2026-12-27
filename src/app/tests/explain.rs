//! Schritt 14, UX-Pass 2: Tooltips, Keyboard-Chip, Kontext-Satz, „i“-Boxen, Rollen-Etiketten,
//! Erster Start, Tastenkürzel (`docs/design/ux-pass-2.md`).

use super::hands::piano_runtime;
use super::*;

use crate::hands::HandMode;
use crate::{Group, SHORTCUTS};

/// Maus auf die Mitte von `key` und so lange ruhen lassen, bis ein Tooltip erscheinen müsste.
fn hover(rt: &mut Runtime<State>, key: &str) {
    let r = rect(rt, key);
    rt.pointer_move(r[0] + r[2] * 0.5, r[1] + r[3] * 0.5);
    rt.frame(0.0);
    rt.frame(style::HINT_DELAY_S + 0.05);
    rt.frame(0.0);
}

fn away(rt: &mut Runtime<State>) {
    rt.pointer_move(2.0, 880.0);
    rt.frame(0.0);
}

fn texts_in(rt: &Runtime<State>, key: &str) -> String {
    let r = rect(rt, key);
    let inside = |e: &rune::ElementInfo| {
        e.rect[0] >= r[0] - 0.5
            && e.rect[1] >= r[1] - 0.5
            && e.rect[0] + e.rect[2] <= r[0] + r[2] + 0.5
            && e.rect[1] + e.rect[3] <= r[1] + r[3] + 0.5
    };
    rt.elements()
        .into_iter()
        .filter(inside)
        .filter_map(|e| e.text)
        .collect::<Vec<_>>()
        .join(" | ")
}

// ─────────── Tooltip im Hinweis-Stil ───────────

/// Ein Tooltip erscheint erst nach der Ruhezeit, unter dem Element, und verschwindet beim
/// Verlassen; auch an einem ausgegrauten Element.
#[test]
fn tooltips_appear_after_a_rest_and_go_on_leave() {
    let mut rt = runtime();
    assert!(element(&rt, "wait").disabled);
    let r = rect(&rt, "wait");
    rt.pointer_move(r[0] + r[2] * 0.5, r[1] + r[3] * 0.5);
    rt.frame(0.0);
    rt.frame(0.1);
    assert!(rt.find("hint-wait").is_none(), "noch nicht nach 0,1 s");
    rt.frame(style::HINT_DELAY_S);
    rt.frame(0.0);
    assert!(rt.find("hint-wait").is_some());
    let hint = rect(&rt, "hint-wait");
    assert!(
        hint[1] >= r[1] + r[3],
        "unter dem Schalter: {hint:?} / {r:?}"
    );
    assert!(
        hint[2] <= style::HINT_MAX_W + 0.5,
        "höchstens 360 pt: {hint:?}"
    );
    // Die Ebene muss Platz bieten, sonst bricht der Text nach jedem Wort um (war so).
    assert!(hint[2] >= 250.0, "nicht auf Mindestbreite: {hint:?}");
    let shown = texts_in(&rt, "hint-wait");
    assert!(
        shown.contains(crate::i18n::DE.toolbar.wait_needs_keyboard),
        "{shown}"
    );
    away(&mut rt);
    assert!(rt.find("hint-wait").is_none());
}

/// Regel 1: Jedes ausgegraute Bedienelement hat einen Tooltip. Geprüft in allen Lagen, in
/// denen etwas ausgegraut sein kann (Audit-Liste in `ux-pass-2.md`).
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn every_grayed_out_control_explains_itself() {
    fn check(rt: &mut Runtime<State>, situation: &str) -> usize {
        let disabled: Vec<String> = rt
            .elements()
            .into_iter()
            .filter(|e| e.disabled && matches!(e.role, "button" | "switch"))
            .filter_map(|e| e.key)
            .collect();
        for key in &disabled {
            hover(rt, key);
            assert!(
                rt.find(&format!("hint-{key}")).is_some(),
                "{situation}: „{key}“ ist ausgegraut ohne Tooltip"
            );
            away(rt);
        }
        disabled.len()
    }
    // Ohne Keyboard und ohne Loop: Warte-Modus und „Tempo steigern“.
    let mut rt = runtime();
    assert_eq!(check(&mut rt, "ohne Keyboard"), 2);
    assert!(element(&rt, "ramp").disabled);
    // Tempo steigern an, ohne Keyboard, Start und Schritt am unteren Rand, Ziel 100 %: „nur
    // wenn fehlerfrei“ und die Stepper-Grenzen.
    change(&mut rt, |s| {
        s.set_loop(LoopSpan::new(4.0, 8.0), true);
        s.set_ramp(crate::aids::RampSettings {
            on: true,
            start_pct: 25,
            step_pct: 1,
            ..Default::default()
        });
    });
    assert!(element(&rt, "ramp-clean").disabled);
    assert!(element(&rt, "ramp-start-down").disabled);
    assert!(element(&rt, "ramp-step-down").disabled);
    assert!(
        element(&rt, "ramp-target-up").disabled,
        "Ziel 100 % ist die Grenze"
    );
    assert_eq!(check(&mut rt, "Tempo steigern ohne Keyboard"), 5);
    change(&mut rt, |s| {
        s.set_ramp(crate::aids::RampSettings {
            on: true,
            start_pct: 100,
            target_pct: 100,
            step_pct: 20,
            ..Default::default()
        });
    });
    assert!(element(&rt, "ramp-target-up").disabled);
    check(&mut rt, "Tempo steigern am oberen Rand");
    // Ohne Song: Zurück, Play, Loop, Warte-Modus.
    let dir = TempDir::new("explain-start");
    let mut rt = runtime_with(&dir);
    change(&mut rt, |s| s.show_sample_start_screen());
    assert_eq!(check(&mut rt, "ohne Song"), 4);
    // Trennpunkt am unteren und oberen Rand.
    let mut rt = piano_runtime();
    change(&mut rt, |s| {
        s.set_hand_split(Some(crate::app::HAND_SPLIT_MIN))
    });
    assert!(element(&rt, "hand-split-down").disabled);
    check(&mut rt, "Trennpunkt ganz unten");
    change(&mut rt, |s| {
        s.set_hand_split(Some(crate::app::HAND_SPLIT_MAX))
    });
    assert!(element(&rt, "hand-split-up").disabled);
    check(&mut rt, "Trennpunkt ganz oben");
    // MIDI-Ausgang getrennt und nicht wieder da: „Erneut verbinden“.
    let mut rt = runtime();
    change(&mut rt, |s| {
        s.lost_output = Some("MB PRO.DX".into());
        s.output_notice = Some((crate::i18n::DE.sound.output_lost)("MB PRO.DX"));
    });
    assert!(element(&rt, "reconnect").disabled);
    check(&mut rt, "Ausgang getrennt");
}

// ─────────── Keyboard-Chip ───────────

fn chip(rt: &Runtime<State>) -> String {
    let name = element(rt, "device-name").text.unwrap_or_default();
    match rt.find("device-suffix") {
        Some(_) => format!(
            "{name}{}",
            element(rt, "device-suffix")
                .text
                .unwrap_or_default()
                .replace('\u{a0}', " ")
        ),
        None => name,
    }
}

/// Die Zustände aus der Tabelle: kein Eingang, Eingang ohne Taste, verbunden. Der Eingang des
/// spielenden MIDI-Ausgangs zählt nicht (ein Soundmodul ist kein Keyboard).
#[test]
fn the_chip_says_what_is_missing_and_what_to_do() {
    let mut rt = runtime();
    assert_eq!(rt.state.chip_state(), ChipState::NoInput);
    assert_eq!(chip(&rt), "Kein MIDI-Keyboard – anschließen");

    publish_devices(&mut rt, &["Digital Piano"], false, &[]);
    assert_eq!(
        rt.state.chip_state(),
        ChipState::PressKey("Digital Piano".into())
    );
    assert_eq!(chip(&rt), "Digital Piano – Taste drücken");
    let hint = ui::chip_hint(&crate::i18n::DE, &rt.state.chip_state());
    assert_eq!(hint.title, crate::i18n::DE.menus.hint_press_key_title);
    assert!(hint.body.starts_with("Drück eine Taste am „Digital Piano“"));
    assert!(element(&rt, "wait").disabled, "Sanduhr gedimmt");
    assert_eq!(
        ui::wait_hint(&rt.state).body,
        "Drück eine Taste am „Digital Piano“. Dann wartet myPiano bei jeder Note auf dich."
    );

    // Nur der Eingang des spielenden Ausgangs: kein Kandidat.
    rt.state.output = Some("MB PRO.DX".into());
    publish_devices(&mut rt, &["MB PRO.DX"], false, &["MB PRO.DX"]);
    assert_eq!(rt.state.chip_state(), ChipState::NoInput);
    rt.state.output = None;

    let _keyboard = plug(&mut rt, &[PIANO]);
    assert_eq!(rt.state.chip_state(), ChipState::Connected(PIANO.into()));
    assert_eq!(chip(&rt), PIANO);
    assert!(!element(&rt, "wait").disabled);
    assert_eq!(ui::wait_hint(&rt.state).title, "Warte-Modus (W)");
}

/// Klangquelle lädt (Wechsel, die alte spielt weiter): Akzent, „– lädt…“. Danach wieder der
/// Keyboard-Zustand.
#[test]
fn the_chip_shows_a_loading_sound_source() {
    let dir = TempDir::new("chip-loading");
    font_dir(&dir, &[("chip-a.sf2", PIANO_GM), ("chip-b.sf2", PIANO_GM)]);
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    rt.update(|s, tx| ui::pick_device_menu(s, "font:1", tx));
    // Direkt nach der Wahl, bevor ein Frame das Ergebnis abholen kann.
    assert_eq!(
        rt.state.chip_state(),
        ChipState::Loading(rt.state.font_title("chip-b.sf2"))
    );
    let hint = ui::chip_hint(&crate::i18n::DE, &rt.state.chip_state());
    assert_eq!(hint.title, crate::i18n::DE.menus.hint_loading_title);
    assert_eq!(
        ui::chip_text(&crate::i18n::DE, &rt.state.chip_state()).1,
        Some(crate::i18n::DE.menus.chip_loading)
    );
    wait_loaded(&mut rt);
    assert_eq!(rt.state.chip_state(), ChipState::NoInput);
}

/// MIDI-Ausgang weg: Chip rot „<Gerät> getrennt“ mit der SoundFont im Tooltip, Hinweis über der
/// Roll mit „Erneut verbinden“ (aktiv erst, wenn das Gerät wieder da ist).
#[test]
fn a_lost_midi_output_turns_the_chip_red_and_offers_to_reconnect() {
    let dir = TempDir::new("chip-lost");
    font_dir(&dir, &[("chip-lost.sf2", PIANO_GM)]);
    fake_port("Modul C");
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    publish_devices(&mut rt, &[], false, &["Modul C"]);
    pick(&mut rt, "out:0");
    wait_loaded(&mut rt);
    assert_eq!(rt.state.output.as_deref(), Some("Modul C"));

    publish_devices(&mut rt, &[], false, &[]);
    wait_loaded(&mut rt);
    let state = rt.state.chip_state();
    assert_eq!(
        state,
        ChipState::Lost {
            port: "Modul C".into(),
            font: rt.state.font_title("chip-lost.sf2"),
        }
    );
    assert_eq!(chip(&rt), (crate::i18n::DE.menus.chip_lost)("Modul C"));
    let hint = ui::chip_hint(&crate::i18n::DE, &state);
    assert_eq!(hint.title, crate::i18n::DE.menus.hint_lost_title);
    assert!(hint.body.contains("Steck das Gerät wieder ein"));
    assert!(element(&rt, "reconnect").disabled, "Gerät noch weg");

    publish_devices(&mut rt, &[], false, &["Modul C"]);
    assert!(!element(&rt, "reconnect").disabled);
    click(&mut rt, "reconnect");
    wait_loaded(&mut rt);
    assert_eq!(rt.state.output.as_deref(), Some("Modul C"));
    assert_eq!(rt.state.lost_output, None);
    assert_eq!(rt.state.chip_state(), ChipState::NoInput);
}

// ─────────── Seitenleiste ───────────

/// Kontext-Satz je Modus, mit und ohne Warte-Modus (Texte aus der Spezifikation).
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn the_context_sentence_follows_the_practice_mode() {
    use ui::{plain_text, practice_context};
    let cases = [
        (
            HandMode::Right,
            false,
            "Du spielst die rechte Hand. Die linke spielt myPiano leise mit.",
        ),
        (
            HandMode::Right,
            true,
            "Du spielst die rechte Hand. Die linke spielt myPiano leise mit. Im Warte-Modus \
             wartet es nur auf rechts.",
        ),
        (
            HandMode::Left,
            false,
            "Du spielst die linke Hand. Die rechte spielt myPiano leise mit.",
        ),
        (
            HandMode::Left,
            true,
            "Du spielst die linke Hand. Die rechte spielt myPiano leise mit. Im Warte-Modus \
             wartet es nur auf links.",
        ),
        (
            HandMode::Both,
            false,
            "Du spielst beide Hände. myPiano spielt nur die Begleitung.",
        ),
        (
            HandMode::Both,
            true,
            "Du spielst beide Hände. myPiano spielt nur die Begleitung. Im Warte-Modus wartet \
             es auf beide Hände.",
        ),
    ];
    for (mode, wait, want) in cases {
        assert_eq!(
            plain_text(practice_context(&crate::i18n::DE, mode, wait)),
            want,
            "{mode:?}"
        );
    }
    assert!(practice_context(&crate::i18n::DE, HandMode::Right, false).contains("**rechte Hand**"));

    // Im Fenster: folgt Modus und Warte-Modus.
    let mut rt = piano_runtime();
    let label = |rt: &Runtime<State>| element(rt, "practice-context").label.unwrap_or_default();
    assert!(label(&rt).starts_with("Du spielst beide Hände."));
    click(&mut rt, "hands-left");
    assert_eq!(
        label(&rt),
        "Du spielst die linke Hand. Die rechte spielt myPiano leise mit."
    );
    let _keyboard = plug(&mut rt, &[PIANO]);
    letter(&mut rt, "w");
    assert!(label(&rt).ends_with("Im Warte-Modus wartet es nur auf links."));
    // Ohne Hände: kein Abschnitt, kein Satz.
    let rt = runtime();
    assert!(rt.find("practice-context").is_none());
}

/// „i“ öffnet die Info-Box direkt darunter, erneuter Klick oder Esc schließt.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn info_buttons_open_and_close_their_box() {
    let mut rt = piano_runtime();
    assert!(rt.find("info-practice-box").is_none());
    click(&mut rt, "info-practice");
    assert_eq!(rt.state.info, Some(InfoTopic::Practice));
    let text = texts_in(&rt, "info-practice-box");
    assert!(
        text.contains(crate::i18n::DE.practice.practice_title),
        "{text}"
    );
    assert!(rect(&rt, "info-practice-box")[1] > rect(&rt, "info-practice")[1]);
    click(&mut rt, "info-practice");
    assert!(rt.find("info-practice-box").is_none());

    click(&mut rt, "info-split");
    let text = texts_in(&rt, "info-split-box");
    assert!(text.contains("Gilt nur für diesen Song"), "{text}");
    assert!(
        rect(&rt, "info-split-box")[1] > rect(&rt, "hand-split")[1],
        "unter dem Trennpunkt"
    );
    key(&mut rt, Key::Escape);
    assert!(rt.find("info-split-box").is_none());
}

/// „DU“ an der geübten Hand, „APP“ an der mitgespielten, bei „Beide“ zweimal „DU“; Stimmen
/// ohne Hand ohne Etikett.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn hands_carry_role_tags() {
    let mut rt = piano_runtime();
    let hands = rt.state.song.hands.unwrap();
    let (r, l) = (hands.voice(Hand::Right), hands.voice(Hand::Left));
    let tag = |rt: &Runtime<State>, i: usize| {
        rt.find(&format!("role-{i}"))
            .map(|_| element(rt, &format!("role-{i}")).label.unwrap_or_default())
    };
    assert_eq!(tag(&rt, r).as_deref(), Some("DU"));
    assert_eq!(tag(&rt, l).as_deref(), Some("DU"));
    click(&mut rt, "hands-right");
    assert_eq!(tag(&rt, r).as_deref(), Some("DU"));
    assert_eq!(tag(&rt, l).as_deref(), Some("APP"));
    click(&mut rt, "hands-left");
    assert_eq!(tag(&rt, r).as_deref(), Some("APP"));
    assert_eq!(tag(&rt, l).as_deref(), Some("DU"));
    for (i, v) in rt.state.song.voices.iter().enumerate() {
        if v.hand.is_none() {
            assert_eq!(tag(&rt, i), None, "{}", v.name);
        }
    }
}

use crate::hands::Hand;

// ─────────── Erster Start ───────────

/// Nur bei leerer Bibliothek (noch nie ein Song geöffnet); danach die Liste. Hilfe → Erste
/// Schritte zeigt ihn einmal auch mit gefüllter Bibliothek, bis ein Song geöffnet oder er
/// geschlossen wird.
#[test]
fn the_welcome_screen_shows_only_with_an_empty_library() {
    let dir = TempDir::new("welcome");
    let mut rt = runtime_with(&dir);
    assert!(rt.state.welcome_shown());
    assert!(rt.find("welcome").is_some());
    assert!(rt.find("start-screen").is_none() && rt.find("voices").is_none());
    for i in 0..3 {
        assert!(rt.find(&format!("welcome-step-{i}")).is_some());
    }
    assert_eq!(
        element(&rt, "welcome-tag-2").text.as_deref(),
        Some(crate::i18n::DE.songs.tag_optional)
    );
    let _keyboard = plug(&mut rt, &[PIANO]);
    assert_eq!(
        element(&rt, "welcome-tag-2").text.as_deref(),
        Some(crate::i18n::DE.songs.tag_connected),
        "Keyboard schon da: ✓"
    );
    assert!(rt.find("welcome-drop").is_some());
    assert!(
        rt.find("welcome-close").is_none(),
        "Erster Start: kein Schließen"
    );

    let song = copy_song(&dir, DEFAULT_SONG, "erst.mid");
    open(&mut rt, &song);
    assert!(!rt.state.welcome_shown());
    assert!(rt.find("roll").is_some());

    // Neustart mit gefüllter Bibliothek: Startbildschirm, kein Willkommen.
    let mut rt = restart(rt, &dir);
    assert!(rt.find("welcome").is_none());
    assert!(rt.find("start-screen").is_some());
    // Auch nach „Liste leeren“ nicht: Die Einstellungen der Songs bleiben.
    change(&mut rt, |s| s.clear_recent());
    assert!(rt.find("welcome").is_none());

    // Menü Hilfe → Erste Schritte.
    let menu = menu::items(&crate::i18n::DE, &rt.state.recent);
    let welcome = menu
        .iter()
        .find(|m| m.title() == crate::i18n::DE.menus.welcome)
        .unwrap();
    rt.update(|s, tx| {
        welcome.invoke(s, tx);
    });
    rt.frame(0.0);
    assert!(rt.find("welcome").is_some());
    click(&mut rt, "welcome-close");
    assert!(rt.find("welcome").is_none());
    change(&mut rt, |s| s.show_welcome());
    key(&mut rt, Key::Escape);
    assert!(rt.find("welcome").is_none(), "Esc schließt");
}

// ─────────── Tastenkürzel ───────────

/// Alle Tasten, die irgendwer drücken könnte: Buchstaben, Ziffern, Satzzeichen, Pfeile usw.
fn all_keys() -> Vec<KeyEvent> {
    let mut keys: Vec<Key> = (b' '..=b'~')
        .map(|c| Key::Text((c as char).to_string()))
        .collect();
    keys.extend(["ß", "ä", "ö", "ü"].map(|t| Key::Text(t.into())));
    keys.extend([
        Key::Left,
        Key::Right,
        Key::Up,
        Key::Down,
        Key::Enter,
        Key::Tab,
        Key::Home,
        Key::End,
        Key::PageUp,
        Key::PageDown,
        Key::Backspace,
        Key::Delete,
    ]);
    keys.into_iter()
        .flat_map(|key| {
            [false, true].map(|shift| KeyEvent {
                key: key.clone(),
                mods: rune::Mods {
                    shift,
                    ..Default::default()
                },
            })
        })
        .collect()
}

/// Jede belegte Taste steht in der Übersicht: Was `on_key`/`on_key_capture` nehmen, löst
/// genau eine Zeile von `SHORTCUTS` aus, und jede Zeile hat Tastenkappe und Gruppe in der
/// Übersicht.
#[test]
fn every_bound_key_is_listed_in_the_shortcut_overview() {
    let listed: Vec<String> = Group::ALL
        .into_iter()
        .flat_map(|g| ui::shortcut_rows(&crate::i18n::DE, g))
        .map(|(caps, _)| caps)
        .collect();
    for sc in SHORTCUTS {
        assert!(
            listed.contains(&ui::shortcut_caps(&crate::i18n::DE, sc)),
            "{sc:?}"
        );
    }
    let mut rt = runtime();
    for ev in all_keys() {
        let mut taken = false;
        rt.update(|s, tx| {
            taken = on_key_capture(s, &ev, tx) || on_key(s, &ev, tx);
            // ? öffnet die Übersicht, die dann alle Tasten nimmt: wieder zu.
            s.shortcuts_open = false;
        });
        let native = rt.state.native_menu;
        let bound = shortcut_for(&ev, true, native).or_else(|| shortcut_for(&ev, false, native));
        assert_eq!(
            taken,
            bound.is_some(),
            "{:?} (Shift {}): genommen {taken}, in der Übersicht {:?}",
            ev.key,
            ev.mods.shift,
            bound.map(|b| b.caps)
        );
    }
    // ⌘O: nimmt das Menü, mit dem Kürzel aus derselben Tabelle.
    assert_eq!(menu_shortcut(Action::Open).as_deref(), Some("cmd+o"));
}

/// ? öffnet die Übersicht (zwei Spalten, Gruppen der Spezifikation), ? oder Esc schließt;
/// solange sie offen ist, wirken andere Tasten nicht.
#[test]
fn question_mark_opens_the_shortcut_overview() {
    let mut rt = runtime();
    letter(&mut rt, "?");
    assert!(rt.find("shortcuts").is_some());
    let text = texts_in(&rt, "shortcuts");
    for want in [
        "WIEDERGABE",
        "ÜBEN",
        "DATEI",
        "HILFE",
        "Leertaste",
        "Play / Pause",
        crate::i18n::DE.platform.open_cap,
        "Warte-Modus an / aus",
    ] {
        assert!(text.contains(want), "{want} fehlt: {text}");
    }
    let wiedergabe = rect(&rt, "shortcut-group-Playback");
    let practice = rect(&rt, "shortcut-group-Practice");
    assert!(practice[0] > wiedergabe[0] + 100.0, "zwei Spalten");
    rt.key(space());
    rt.frame(0.0);
    assert!(
        !rt.state.clock.is_playing(),
        "Leertaste wirkt nicht dahinter"
    );
    letter(&mut rt, "?");
    assert!(rt.find("shortcuts").is_none());
    letter(&mut rt, "?");
    key(&mut rt, Key::Escape);
    assert!(rt.find("shortcuts").is_none());
}
