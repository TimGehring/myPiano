//! Schritt 19 (Windows-Port, Teil 1): ohne natives Menü (`State::native_menu`) ein Menü-Knopf
//! in der Bedienleiste mit den Funktionen von Ablage und Hilfe, Strg+O über `on_key`, und
//! Platz für die Fensterknöpfe, die Rune auf Windows rechts über die Leiste zeichnet. Die Tests
//! stellen den Schalter selbst um und laufen deshalb auf jedem System.

use super::*;

/// Drei Fensterknöpfe à 46 pt (`rune::Titlebar::CAPTION_BUTTON_WIDTH`), wie Rune sie auf
/// Windows in `chrome_insets().trailing` meldet.
const CAPTIONS: f32 = 3.0 * rune::Titlebar::CAPTION_BUTTON_WIDTH;

fn windows_runtime(rt: &mut Runtime<State>) {
    rt.update(|s, _| s.native_menu = false);
    rt.set_chrome_insets(rune::ChromeInsets::new(0.0, CAPTIONS, style::TOOLBAR_H));
    rt.frame(0.0);
}

/// Mit nativem Menü (macOS) kein Menü-Knopf; ohne steht er ganz links vor „Öffnen“.
#[test]
fn without_a_native_menu_the_toolbar_has_a_menu_button() {
    let mut rt = runtime();
    assert!(rt.state.native_menu == crate::platform::NATIVE_MENU);
    rt.update(|s, _| s.native_menu = true);
    rt.frame(0.0);
    assert!(rt.find("app-menu").is_none());
    windows_runtime(&mut rt);
    let menu = rect(&rt, "app-menu");
    assert!((menu[0] - style::TOOLBAR_PX).abs() < 0.5, "{menu:?}");
    assert!(
        rect(&rt, "open")[0] > menu[0] + menu[2],
        "„Öffnen“ rechts daneben"
    );
}

/// Rechts bleibt Platz für Minimieren/Maximieren/Schließen, die Wiedergabe-Gruppe bleibt in
/// der Fenstermitte, und in jeder Breite ab dem kleinsten Fenster überlappt nichts (wie
/// `the_toolbar_fits_with_a_keyboard_at_every_width`, mit Fensterknöpfen und Menü-Knopf).
#[test]
fn the_toolbar_leaves_room_for_the_caption_buttons() {
    let mut rt = runtime();
    windows_runtime(&mut rt);
    let transport = rect(&rt, "transport");
    let center = transport[0] + transport[2] * 0.5;
    assert!((center - WIDE.0 * 0.5).abs() < 0.5, "Mitte {center}");
    let toggle = rect(&rt, "voices-toggle");
    assert!(
        toggle[0] + toggle[2] <= WIDE.0 - CAPTIONS - 4.0,
        "Seitenleisten-Knopf unter den Fensterknöpfen: {toggle:?}"
    );

    let _keyboard = plug(&mut rt, &["Ein sehr langer Name für ein MIDI-Keyboard"]);
    let mut overlaps = Vec::new();
    for w in (style::MIN_WINDOW_WITH_CAPTIONS.0 as u32..=1440).step_by(10) {
        let w = w as f32;
        rt.set_viewport((w, 800.0), 1.0);
        rt.frame(0.0);
        let transport = rect(&rt, "transport");
        let speed = rect(&rt, "speed");
        if transport[0] + transport[2] + 4.0 > speed[0] {
            overlaps.push((w, transport[0] + transport[2] + 4.0 - speed[0]));
        }
        let names = rect(&rt, "song-title");
        if names[0] + names[2] + 4.0 > transport[0] {
            overlaps.push((w, names[0] + names[2] + 4.0 - transport[0]));
        }
        let toggle = rect(&rt, "voices-toggle");
        assert!(
            toggle[0] + toggle[2] <= w - CAPTIONS + 0.5,
            "Breite {w}: unter den Fensterknöpfen ({toggle:?})"
        );
        let device = rect(&rt, "device");
        assert!(
            device[2] >= style::SMALL_BTN - 0.5,
            "Breite {w}: Gerät {device:?}"
        );
    }
    assert!(
        overlaps.is_empty(),
        "Überlappung (Breite, pt): {overlaps:?}"
    );
}

/// Der Menü-Knopf bietet, was auf macOS im Menü steht: Öffnen, Zuletzt geöffnet (fehlende
/// Dateien aus), Liste leeren, Erste Schritte, Tastenkürzel.
#[test]
fn the_menu_button_offers_the_mac_menu_functions() {
    let dir = TempDir::new("app-menu");
    let a = copy_song(&dir, DEFAULT_SONG, "erster.mid");
    let b = copy_song(&dir, FORMAT0_SONG, "zweiter.mid");
    let mut rt = runtime_with(&dir);
    windows_runtime(&mut rt);
    click(&mut rt, "app-menu");
    let menu = rt.popup_menu().expect("Menü offen").clone();
    assert!(menu.find("file-open").is_some_and(|i| i.is_enabled()));
    assert!(menu.find("recent-none").is_some_and(|i| !i.is_enabled()));
    assert!(menu.find("recent-clear").is_some_and(|i| !i.is_enabled()));
    rt.resolve_popup(None).unwrap();

    open(&mut rt, &a);
    open(&mut rt, &b);
    click(&mut rt, "app-menu");
    let menu = rt.popup_menu().expect("Menü offen").clone();
    let titles: Vec<String> = rt.state.recent.iter().map(|r| r.title.clone()).collect();
    assert_eq!(titles.len(), 2);
    for (i, title) in titles.iter().enumerate() {
        let item = menu.find(&format!("recent-{i}")).expect("Eintrag");
        assert_eq!(item.title(), title.as_str());
        assert!(item.is_enabled());
    }
    assert!(menu.find("recent-none").is_none());
    assert!(menu.find("recent-clear").is_some_and(|i| i.is_enabled()));
    assert!(menu.find("help-welcome").is_some());
    assert!(menu.find("help-shortcuts").is_some());
    let first = titles.iter().position(|t| t == "erster").unwrap();
    rt.resolve_popup(Some(&format!("recent-{first}"))).unwrap();
    rt.frame(0.0);
    assert_eq!(rt.state.song_title, "erster");

    click(&mut rt, "app-menu");
    rt.resolve_popup(Some("help-shortcuts")).unwrap();
    rt.frame(0.0);
    assert!(rt.state.shortcuts_open);
    rt.update(|s, _| s.toggle_shortcuts());
    rt.frame(0.0);

    click(&mut rt, "app-menu");
    rt.resolve_popup(Some("file-open")).unwrap();
    rt.frame(0.0);
    assert!(rt.file_dialog().is_some(), "Öffnen-Dialog");
    rt.resolve_file_dialog_files(None).unwrap();
    rt.frame(0.0);

    click(&mut rt, "app-menu");
    rt.resolve_popup(Some("recent-clear")).unwrap();
    rt.frame(0.0);
    assert!(rt.state.recent.is_empty());

    click(&mut rt, "app-menu");
    rt.resolve_popup(Some("help-welcome")).unwrap();
    rt.frame(0.0);
    assert!(rt.state.welcome_shown());
}

/// Strg+O (Runes `Mods::cmd`) öffnet den Dialog nur ohne natives Menü; mit nimmt das Menü die
/// Taste, `on_key` bleibt draußen.
#[test]
fn ctrl_o_opens_the_dialog_without_a_native_menu() {
    let ctrl_o = KeyEvent {
        key: Key::Text("o".into()),
        mods: rune::Mods {
            cmd: true,
            ctrl: true,
            ..Default::default()
        },
    };
    let mut rt = runtime();
    rt.update(|s, _| s.native_menu = true);
    rt.key(ctrl_o.clone());
    rt.frame(0.0);
    assert!(rt.file_dialog().is_none(), "das Menü nimmt ⌘O");

    windows_runtime(&mut rt);
    rt.key(ctrl_o);
    rt.frame(0.0);
    assert!(rt.file_dialog().is_some(), "Strg+O öffnet den Dialog");
}

/// Windows: Ein zweiter Start (Doppelklick im Explorer, während myPiano läuft) gibt seine
/// Argumente an den ersten (`on_open_args`); relative Pfade gelten zu seinem Arbeitsordner,
/// Schalter zählen nicht, ohne Datei passiert nichts.
#[test]
fn a_second_launch_opens_its_file_in_the_running_window() {
    let dir = TempDir::new("open-args");
    copy_song(&dir, FORMAT0_SONG, "zweiter Start.mid");
    let mut rt = runtime();
    let before = rt.state.song_title.clone();
    let launch = |args: &[&str]| {
        rune::LaunchArgs::new(
            args.iter().map(std::ffi::OsString::from).collect(),
            Some(dir.0.clone()),
        )
    };
    let empty = launch(&["--chords"]);
    rt.update(move |s, tx| on_open_args(s, empty, tx));
    rt.frame(0.0);
    assert_eq!(rt.state.song_title, before, "ohne Datei nichts");
    let with_file = launch(&["--chords", "zweiter Start.mid"]);
    rt.update(move |s, tx| on_open_args(s, with_file, tx));
    rt.frame(0.0);
    assert_eq!(rt.state.song_title, "zweiter Start");
}
