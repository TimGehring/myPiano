use super::*;

/// Ohne Wahl spielt die erste SoundFont des Ordners; das Menü zeigt alle unter
/// „Klangquelle“, die spielende mit Haken.
#[test]
fn the_menu_lists_the_soundfonts_and_checks_the_playing_one() {
    let dir = TempDir::new("fonts-menu");
    font_dir(&dir, &[("menu-b.sf2", PIANO_GM), ("menu-a.sf2", PIANO_GM)]);
    std::fs::write(dir.0.join("soundfonts/liesmich.txt"), b"x").unwrap();
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    assert_eq!(loaded_font(&rt).as_deref(), Some("menu-a.sf2"));
    assert!(rt.state.audio_notice.is_none());

    click(&mut rt, "device");
    let menu = rt.popup_menu().expect("Menü offen").clone();
    assert!(menu.find("font-header").is_some_and(|i| !i.is_enabled()));
    let a = menu.find("font:0").unwrap();
    assert_eq!(a.title(), "menu-a");
    assert!(a.is_checked());
    assert!(menu.find("font:1").is_some_and(|i| !i.is_checked()));
    assert!(menu.find("font:2").is_none(), "nur .sf2");
    assert!(menu.find("font-add").is_some_and(|i| i.is_enabled()));
    assert!(menu.find("font-folder").is_some_and(|i| i.is_enabled()));
    assert!(menu.find("font-song").is_some_and(|i| !i.is_checked()));
    rt.resolve_popup(None).unwrap();
}

/// Wechsel: Die alte SoundFont spielt weiter, bis die neue geladen ist; dann übernimmt
/// die neue an derselben Stelle (kein Sprung in der Roll), die alte hält an.
#[test]
fn switching_soundfonts_keeps_playing_and_the_position() {
    let dir = TempDir::new("fonts-switch");
    font_dir(
        &dir,
        &[("switch-a.sf2", PIANO_GM), ("switch-b.sf2", PIANO_GM)],
    );
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    let old = fake_clock("switch-a.sf2");
    rt.state.seek(3.0);
    rt.state.toggle_play();
    old.set_time(0.0);
    old.set_time(1.5); // 1,5 s gespielt: 4,5 s
    rt.frame(0.0);
    let before = rt.state.clock.position();
    assert!((before - 4.5).abs() < 1e-6, "{before}");
    // Wo die Roll bei dieser Position steht (ohne Display-Thread im Test selbst gesetzt).
    let expected = LiveTargets::new(&rt.state.timeline);
    expected.show(&rt.state.timeline.frame(before), &mut ShowCache::default());
    let roll_expected = expected.roll_offset.get();

    // Wahl ohne Frame danach: Das Ergebnis holt erst `poll` ab.
    rt.update(|s, tx| ui::pick_device_menu(s, "font:1", tx));
    assert_eq!(rt.state.fonts.loading.as_deref(), Some("switch-b.sf2"));
    let menu = ui::device_menu(&rt.state);
    assert_eq!(menu.find("font:1").unwrap().title(), "switch-b (lädt…)");
    assert!(
        menu.find("font:1").unwrap().is_checked(),
        "Haken gleich bei der Wahl"
    );
    assert!(old.is_playing(), "die alte spielt, bis die neue da ist");
    assert_eq!(loaded_font(&rt).as_deref(), Some("switch-a.sf2"));

    wait_loaded(&mut rt);
    let new = fake_clock("switch-b.sf2");
    assert_eq!(loaded_font(&rt).as_deref(), Some("switch-b.sf2"));
    assert!(!old.is_playing(), "alte angehalten (Noten los)");
    assert!(new.is_playing());
    assert!((rt.state.clock.position() - before).abs() < 1e-6);
    rt.frame(0.0);
    let roll_after = rt.state.live.roll_offset.get();
    assert!(
        (roll_after[1] - roll_expected[1]).abs() < 0.5,
        "{roll_expected:?} → {roll_after:?}"
    );
    assert!(rt.state.fonts.loading.is_none());
    assert!(rt.state.fonts.notice.is_none(), "alle Instrumente da");
}

/// Fehlende Programme: rustysynth nimmt Programm 0 (bzw. das kleinste Preset), die App sagt
/// kurz, wie viele fehlen; nach ein paar Sekunden ist der Hinweis weg.
#[test]
fn missing_instruments_show_a_short_notice() {
    let dir = TempDir::new("fonts-missing");
    font_dir(&dir, &[("missing-strings.sf2", STRINGS_ONLY)]);
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    // test.mid hat keine Program Changes: alle Stimmen Programm 0 (Flügel).
    assert_eq!(
        rt.state.fonts.notice.as_deref(),
        Some("1 Instrument fehlt in dieser SoundFont")
    );
    rt.frame(0.0);
    assert!(rt.find("font-notice").is_some());
    rt.frame(FONT_NOTICE_S - 1.0);
    assert!(rt.find("font-notice").is_some());
    rt.frame(1.1);
    rt.frame(0.0);
    assert!(rt.find("font-notice").is_none());
}

/// Wahl global in `library.json`; „Nur für diesen Song“ merkt sie beim Song, andere Songs
/// behalten die globale.
#[test]
fn soundfont_choice_is_saved_globally_and_per_song() {
    let dir = TempDir::new("fonts-save");
    font_dir(&dir, &[("save-a.sf2", PIANO_GM), ("save-b.sf2", PIANO_GM)]);
    let one = copy_song(&dir, DEFAULT_SONG, "eins.mid");
    let two = copy_song(&dir, FORMAT0_SONG, "zwei.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &one);
    pick(&mut rt, "font:1");
    assert_eq!(rt.state.fonts.global.as_deref(), Some("save-b.sf2"));
    // Für Song eins: a.
    pick(&mut rt, "font-song");
    assert_eq!(rt.state.fonts.song.as_deref(), Some("save-b.sf2"));
    pick(&mut rt, "font:0");
    assert_eq!(rt.state.fonts.song.as_deref(), Some("save-a.sf2"));
    assert_eq!(rt.state.fonts.global.as_deref(), Some("save-b.sf2"));
    open(&mut rt, &two);
    assert_eq!(rt.state.fonts.wanted(), Some("save-b.sf2"));
    rt.frame(1.1);
    let saved = library::from_json(&saved_text(&dir)).unwrap();
    assert_eq!(saved.globals.soundfont.as_deref(), Some("save-b.sf2"));

    let mut rt = restart(rt, &dir);
    assert_eq!(rt.state.fonts.global.as_deref(), Some("save-b.sf2"));
    open(&mut rt, &one);
    assert_eq!(rt.state.fonts.wanted(), Some("save-a.sf2"));
    // Wieder aus: global.
    pick(&mut rt, "font-song");
    assert_eq!(rt.state.fonts.wanted(), Some("save-b.sf2"));
}

/// Hinzufügen (Drag-and-drop wie Dialog): Kopie in den Ordner, gleich gewählt; die Quelle
/// bleibt unverändert, andere Dateien prallen ab.
#[test]
fn dropping_a_soundfont_adds_and_selects_it() {
    let dir = TempDir::new("fonts-drop");
    font_dir(&dir, &[("drop-a.sf2", PIANO_GM)]);
    let elsewhere = TempDir::new("fonts-drop-src");
    let src = elsewhere.0.join("Neu.sf2");
    soundfonts::write_test_sf2(&src, STRINGS_ONLY);
    let original = std::fs::read(&src).unwrap();
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &song);
    let root = rect(&rt, "toolbar");
    rt.drop_files(vec![src.clone()], Some((root[0] + 200.0, 400.0)));
    rt.frame(0.0);
    assert_eq!(rt.state.fonts.global.as_deref(), Some("Neu.sf2"));
    assert!(dir.0.join("soundfonts/Neu.sf2").is_file());
    assert_eq!(std::fs::read(&src).unwrap(), original);
    assert_eq!(rt.state.fonts.files.len(), 2);
    assert_eq!(rt.state.song_title, "song", "Song bleibt offen");
}

/// Im Fenster: erst lesen, dann kopieren, dann umschalten. Eine kaputte Datei kommt nicht
/// in den Ordner, und die alte SoundFont spielt weiter.
#[test]
fn adding_in_the_window_loads_first_and_keeps_broken_files_out() {
    let dir = TempDir::new("fonts-add");
    font_dir(&dir, &[("add-a.sf2", PIANO_GM)]);
    let elsewhere = TempDir::new("fonts-add-src");
    let good = elsewhere.0.join("add-neu.sf2");
    soundfonts::write_test_sf2(&good, PIANO_GM);
    let broken = elsewhere.0.join("add-kaputt.sf2");
    std::fs::write(&broken, b"RIFF kaputt").unwrap();
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);

    change(&mut rt, move |s| s.add_soundfont(&broken));
    wait_loaded(&mut rt);
    assert_eq!(loaded_font(&rt).as_deref(), Some("add-a.sf2"));
    assert!(!dir.0.join("soundfonts/add-kaputt.sf2").exists());
    let notice = rt.state.fonts.notice.clone().unwrap();
    assert!(
        notice.starts_with("SoundFont nicht geladen: add-kaputt.sf2"),
        "{notice}"
    );
    assert!(rt.state.audio_notice.is_none(), "kein „Ohne Ton“");

    change(&mut rt, move |s| s.add_soundfont(&good));
    wait_loaded(&mut rt);
    assert_eq!(loaded_font(&rt).as_deref(), Some("add-neu.sf2"));
    assert_eq!(rt.state.fonts.global.as_deref(), Some("add-neu.sf2"));
    assert!(dir.0.join("soundfonts/add-neu.sf2").is_file());
}

/// Lässt sich die gewählte nicht laden, spielt die alte weiter und der Haken geht zurück.
#[test]
fn a_broken_soundfont_in_the_folder_keeps_the_old_one() {
    let dir = TempDir::new("fonts-broken");
    let fonts = font_dir(&dir, &[("broken-a.sf2", PIANO_GM)]);
    std::fs::write(fonts.join("broken-b.sf2"), b"kein SF2").unwrap();
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    rt.state.toggle_play();
    pick(&mut rt, "font:1");
    wait_loaded(&mut rt);
    assert_eq!(loaded_font(&rt).as_deref(), Some("broken-a.sf2"));
    assert_eq!(rt.state.fonts.wanted(), Some("broken-a.sf2"));
    assert!(fake_clock("broken-a.sf2").is_playing());
    assert!(
        rt.state
            .fonts
            .notice
            .as_deref()
            .is_some_and(|n| n.contains("broken-b.sf2")),
        "{:?}",
        rt.state.fonts.notice
    );
}
