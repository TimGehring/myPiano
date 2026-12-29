use super::*;

/// Zwei Abschnitte: Eingabe (Keyboard) und Klangquelle. Ein Modul, das keine Noten schickt,
/// ist nicht angehakt; seine MIDI-Ausgänge stehen unter den Klangquellen.
#[test]
fn the_menu_has_an_input_and_a_sound_section_with_midi_outputs() {
    let dir = TempDir::new("midi-menu");
    font_dir(&dir, &[("menu-gm.sf2", PIANO_GM)]);
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    publish_devices(
        &mut rt,
        &["MB PRO.DX"],
        false,
        &["MB PRO.DX", "MB PRO.DX (1)"],
    );
    let menu = ui::device_menu(&rt.state);
    let ids: Vec<String> = menu
        .entries()
        .iter()
        .map(|e| match e {
            rune::PopupEntry::Item(i) => i.id().to_owned(),
            rune::PopupEntry::Separator => "—".into(),
            _ => "submenu".into(),
        })
        .collect();
    assert_eq!(
        ids,
        [
            "input-header",
            "device:0",
            "—",
            "play-own",
            "—",
            "font-header",
            "font-info",
            "font:0",
            "out:0",
            "out:1",
            "submenu",
            "font-add",
            "font-folder",
            "font-song"
        ]
    );
    assert_eq!(
        menu.find("input-header").unwrap().title(),
        "Eingabe (Keyboard)"
    );
    assert!(
        !menu.find("device:0").unwrap().is_checked(),
        "sendet nie Noten"
    );
    assert_eq!(
        menu.find("out:0").unwrap().title(),
        "MB PRO.DX (MIDI-Ausgang)"
    );
    assert!(menu.find("font:0").unwrap().is_checked());
    assert!(!menu.find("out:0").unwrap().is_checked());
    assert_eq!(rt.state.input.device(), None);
}

/// Ausgang wählen: Die SoundFont spielt weiter, bis der Ausgang offen ist, dann übernimmt
/// er an derselben Stelle, mit dem gespeicherten Latenz-Ausgleich. Das Menü zeigt den Haken
/// und das Untermenü; der Ausgleich wirkt sofort und wird pro Gerät gespeichert.
#[test]
fn choosing_a_midi_output_switches_and_sets_the_latency_compensation() {
    let dir = TempDir::new("midi-choose");
    font_dir(&dir, &[("choose-gm.sf2", PIANO_GM)]);
    fake_port("Modul A");
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    publish_devices(&mut rt, &[], false, &["Modul A"]);
    let font_clock = fake_clock("choose-gm.sf2");
    rt.state.seek(2.0);
    rt.state.toggle_play();
    rt.update(|s, tx| ui::pick_device_menu(s, "out:0", tx));
    assert_eq!(rt.state.fonts.loading.as_deref(), Some("Modul A"));
    assert!(
        font_clock.is_playing(),
        "SoundFont spielt bis zum Umschalten"
    );
    wait_loaded(&mut rt);
    let midi = fake_midi_clock("Modul A");
    assert_eq!(rt.state.output.as_deref(), Some("Modul A"));
    assert!(midi.is_playing());
    assert!(!font_clock.is_playing());
    assert!((midi.position() - 2.0).abs() < 1e-6);
    assert_eq!(midi.display_delay(), 0.0);
    assert_eq!(
        rt.state.input.slot.take_exclude_for_test(),
        Some(Some("Modul A".into()))
    );

    let menu = ui::device_menu(&rt.state);
    assert!(menu.find("out:0").unwrap().is_checked());
    assert!(!menu.find("font:0").unwrap().is_checked());
    let sub = menu
        .entries()
        .iter()
        .find_map(|e| match e {
            rune::PopupEntry::Submenu { title, menu, .. } => Some((title.clone(), menu.clone())),
            _ => None,
        })
        .expect("Untermenü Latenz-Ausgleich");
    assert_eq!(sub.0, (crate::i18n::DE.menus.latency)(0.0));
    assert!(sub.1.find("latency:0").unwrap().is_checked());
    pick(&mut rt, "latency:15");
    assert!((midi.display_delay() - 0.015).abs() < 1e-12);
    pick(&mut rt, "latency-plus");
    pick(&mut rt, "latency-plus");
    assert!((midi.display_delay() - 0.017).abs() < 1e-12);
    let menu = ui::device_menu(&rt.state);
    let sub = menu
        .entries()
        .iter()
        .find_map(|e| match e {
            rune::PopupEntry::Submenu { title, menu, .. } => Some((title.clone(), menu.clone())),
            _ => None,
        })
        .unwrap();
    assert_eq!(sub.0, (crate::i18n::DE.menus.latency)(17.0));
    assert!(sub.1.find("latency-current").unwrap().is_checked());

    rt.state.save_now();
    let saved = saved_text(&dir);
    assert!(saved.contains("\"midi_out\": \"Modul A\""), "{saved}");
    assert!(saved.contains("\"Modul A\": 17"), "{saved}");
    assert!(
        saved.contains("\"soundfont\": \"choose-gm.sf2\"") || saved.contains("\"soundfont\": null"),
        "{saved}"
    );

    // Neustart: Ausgang und Ausgleich kommen zurück.
    rt.state.save_now();
    drop(rt);
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    assert_eq!(rt.state.output.as_deref(), Some("Modul A"));
    assert!((fake_midi_clock("Modul A").display_delay() - 0.017).abs() < 1e-12);

    // Zurück auf die SoundFont: Ausgang nicht mehr gewählt.
    pick(&mut rt, "font:0");
    wait_loaded(&mut rt);
    assert_eq!(rt.state.output, None);
    assert_eq!(loaded_font(&rt).as_deref(), Some("choose-gm.sf2"));
    assert_eq!(rt.state.fonts.wanted_output(), None);
}

/// Sync-Test: ↑/↓ verstellen den Latenz-Ausgleich des spielenden Ausgangs um 1 ms,
/// mit Shift um 10 ms, auch wenn der Tempo-Regler den Fokus hat. Der Wert steht groß in
/// der Roll und wird gespeichert wie über das Menü. Außerhalb des Sync-Tests passiert nichts.
#[test]
fn arrow_keys_tune_the_latency_compensation_in_the_sync_test() {
    let dir = TempDir::new("midi-sync-keys");
    font_dir(&dir, &[("sync-gm.sf2", PIANO_GM)]);
    fake_port("Modul S");
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    rt.hooks.on_key_capture = Some(on_key_capture);
    rt.on_key = Some(on_key);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    publish_devices(&mut rt, &[], false, &["Modul S"]);
    // Fokus auf dem Tempo-Regler: Der nähme ↑/↓ sonst selbst.
    click(&mut rt, "knob");

    // Ohne MIDI-Ausgang: Hinweis statt Zahl, Pfeile ändern nichts.
    rt.update(|s, _| s.sync_test = true);
    rt.frame(0.0);
    assert_eq!(
        element(&rt, "sync-latency-value").text.as_deref(),
        Some("–")
    );
    key(&mut rt, Key::Up);
    assert_eq!(rt.state.playing_latency(), None);

    rt.update(|s, tx| ui::pick_device_menu(s, "out:0", tx));
    wait_loaded(&mut rt);
    let midi = fake_midi_clock("Modul S");
    assert_eq!(
        element(&rt, "sync-latency-value").text.as_deref(),
        Some("0 ms")
    );

    let shift = |rt: &mut Runtime<State>, k: Key| {
        rt.key(KeyEvent {
            key: k,
            mods: rune::Mods {
                shift: true,
                ..Default::default()
            },
        });
        rt.frame(0.0);
    };
    key(&mut rt, Key::Up);
    key(&mut rt, Key::Up);
    shift(&mut rt, Key::Up);
    shift(&mut rt, Key::Up);
    key(&mut rt, Key::Down);
    assert_eq!(rt.state.playing_latency(), Some(21.0));
    assert!((midi.display_delay() - 0.021).abs() < 1e-12);
    assert_eq!(
        element(&rt, "sync-latency-value").text.as_deref(),
        Some("21 ms")
    );
    // Nicht unter 0.
    shift(&mut rt, Key::Down);
    shift(&mut rt, Key::Down);
    shift(&mut rt, Key::Down);
    assert_eq!(rt.state.playing_latency(), Some(0.0));
    key(&mut rt, Key::Up);
    key(&mut rt, Key::Up);
    key(&mut rt, Key::Up);
    rt.state.save_now();
    assert!(
        saved_text(&dir).contains("\"Modul S\": 3"),
        "{}",
        saved_text(&dir)
    );

    // Außerhalb des Sync-Tests: keine Anzeige, Pfeile lassen den Ausgleich in Ruhe.
    rt.update(|s, _| s.sync_test = false);
    rt.frame(0.0);
    assert!(
        !rt.elements()
            .iter()
            .any(|e| e.key.as_deref() == Some("sync-latency"))
    );
    key(&mut rt, Key::Up);
    assert_eq!(rt.state.playing_latency(), Some(3.0));
}

/// Gerät weg: anhalten, zurück auf die zuletzt gewählte SoundFont, Hinweis (bis Play).
#[test]
fn losing_the_midi_output_pauses_and_falls_back_to_the_soundfont() {
    let dir = TempDir::new("midi-lost");
    font_dir(&dir, &[("lost-a.sf2", PIANO_GM), ("lost-b.sf2", PIANO_GM)]);
    fake_port("Modul B");
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    pick(&mut rt, "font:1");
    wait_loaded(&mut rt);
    publish_devices(&mut rt, &[], false, &["Modul B"]);
    pick(&mut rt, "out:0");
    wait_loaded(&mut rt);
    let midi = fake_midi_clock("Modul B");
    rt.state.toggle_play();
    assert!(midi.is_playing());
    publish_devices(&mut rt, &[], false, &[]);
    assert!(!midi.is_playing(), "angehalten");
    assert_eq!(
        rt.state.output_notice.as_deref(),
        Some((crate::i18n::DE.sound.output_lost)("Modul B").as_str())
    );
    wait_loaded(&mut rt);
    assert_eq!(rt.state.output, None);
    assert_eq!(
        loaded_font(&rt).as_deref(),
        Some("lost-b.sf2"),
        "die zuletzt gewählte"
    );
    assert!(!rt.state.clock.is_playing());
    rt.frame(0.0);
    assert!(rt.find("output-notice").is_some());
    rt.update(|s, _| s.toggle_play());
    rt.frame(0.0);
    assert!(rt.find("output-notice").is_none());
}

/// Lässt sich der gespeicherte Ausgang beim Start nicht öffnen, klingt die SoundFont,
/// mit Hinweis.
#[test]
fn a_missing_output_at_start_plays_the_soundfont_with_a_notice() {
    let dir = TempDir::new("midi-missing");
    font_dir(&dir, &[("missing-gm.sf2", PIANO_GM)]);
    std::fs::write(
        dir.0.join("library.json"),
        r#"{"schema": 1, "globals": {"midi_out": "Nicht da"}}"#,
    )
    .unwrap();
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    assert_eq!(rt.state.fonts.wanted_output(), Some("Nicht da"));
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    wait_loaded(&mut rt);
    assert_eq!(loaded_font(&rt).as_deref(), Some("missing-gm.sf2"));
    assert_eq!(rt.state.output, None);
    assert!(
        rt.state
            .output_notice
            .as_deref()
            .is_some_and(|n| n.contains("Nicht da")),
        "{:?}",
        rt.state.output_notice
    );
    assert!(rt.state.audio_notice.is_none(), "es klingt");
}

/// „Nur für diesen Song“ mit Ausgang: Der Song merkt den Ausgang, ein anderer Song spielt
/// die globale SoundFont.
#[test]
fn a_midi_output_can_be_chosen_for_one_song() {
    let dir = TempDir::new("midi-song");
    font_dir(&dir, &[("song-gm.sf2", PIANO_GM)]);
    fake_port("Modul C");
    let a = copy_song(&dir, DEFAULT_SONG, "a.mid");
    let b = copy_song(&dir, FORMAT0_SONG, "b.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &a);
    wait_loaded(&mut rt);
    publish_devices(&mut rt, &[], false, &["Modul C"]);
    pick(&mut rt, "font-song");
    pick(&mut rt, "out:0");
    wait_loaded(&mut rt);
    assert_eq!(rt.state.output.as_deref(), Some("Modul C"));
    assert_eq!(rt.state.fonts.global_out, None);
    open(&mut rt, &b);
    wait_loaded(&mut rt);
    assert_eq!(rt.state.output, None);
    assert_eq!(loaded_font(&rt).as_deref(), Some("song-gm.sf2"));
    open(&mut rt, &a);
    wait_loaded(&mut rt);
    assert_eq!(rt.state.output.as_deref(), Some("Modul C"));
    assert!(
        ui::device_menu(&rt.state)
            .find("font-song")
            .unwrap()
            .is_checked()
    );
}

/// Eigene Töne gehen an die gewählte Klangquelle, also auch an den Ausgang.
#[test]
fn own_notes_go_to_the_midi_output() {
    let dir = TempDir::new("midi-own");
    font_dir(&dir, &[("own-gm.sf2", PIANO_GM)]);
    fake_port("Modul D");
    let song = copy_song(&dir, DEFAULT_SONG, "song.mid");
    let mut rt = font_runtime(&dir);
    open(&mut rt, &song);
    wait_loaded(&mut rt);
    publish_devices(&mut rt, &["Digital Piano"], true, &["Modul D"]);
    pick(&mut rt, "out:0");
    wait_loaded(&mut rt);
    rt.update(|s, _| s.set_play_own(true));
    let mut keys = input::FakeKeyboard::plug(&rt.state.input.feed);
    keys.down(64);
    // Wie der Display-Clock-Thread (läuft im Test nicht): Töne abholen, an die Uhr.
    let st = &mut rt.state;
    if let Some(side) = st.input.side.as_mut() {
        side.drain(st.clock.as_ref(), &st.timeline, &st.live);
    }
    let midi = fake_midi_clock("Modul D");
    assert!(midi.notes.lock().unwrap().contains(&(64, 100, true)));
}

/// Das Keyboard, das Noten geschickt hat (oder gewählt wurde), wird gespeichert und beim
/// Start dem Watcher als Wahl gegeben.
#[test]
fn the_chosen_keyboard_is_remembered() {
    let dir = TempDir::new("keyboard-chosen");
    let mut rt = runtime_with(&dir);
    publish_devices(&mut rt, &["Digital Piano", "MB PRO.DX"], true, &[]);
    rt.state.save_now();
    assert!(saved_text(&dir).contains("\"keyboard\": \"Digital Piano\""));
    let rt = restart(rt, &dir);
    assert_eq!(rt.state.input.chosen.as_deref(), Some("Digital Piano"));
    assert_eq!(
        rt.state.input.slot.take_choice_for_test(),
        Some(Some("Digital Piano".into()))
    );
}

#[test]
fn show_folder_in_finder_opens_the_soundfont_folder() {
    let dir = TempDir::new("fonts-reveal");
    let mut rt = runtime_with(&dir);
    rt.state.fonts.reveal = record_reveal;
    pick(&mut rt, "font-folder");
    assert!(REVEALED.lock().unwrap().contains(&dir.0.join("soundfonts")));
    // Ohne SoundFont: Eintrag sagt es, „Nur für diesen Song“ geht nicht.
    let menu = ui::device_menu(&rt.state);
    assert!(menu.find("font-none").is_some_and(|i| !i.is_enabled()));
    assert!(menu.find("font-song").is_some_and(|i| !i.is_enabled()));
}

/// Echter Wechsel der SoundFont am Audiogerät, **still** (pausiert): zwei Streams
/// nacheinander, der alte endet im Thread `retire-clock`. Prüft, dass das ohne Panic und
/// ohne Sprung geht. `MYPIANO_SOUNDFONT_A=… MYPIANO_SOUNDFONT_B=… cargo test -- --ignored
/// real_soundfont_switch --nocapture`
#[test]
#[ignore = "braucht Audiogerät und zwei SoundFonts (MYPIANO_SOUNDFONT_A/B)"]
fn real_soundfont_switch() {
    let a = std::env::var("MYPIANO_SOUNDFONT_A").expect("MYPIANO_SOUNDFONT_A");
    let b = std::env::var("MYPIANO_SOUNDFONT_B").expect("MYPIANO_SOUNDFONT_B");
    let song = load_song(DEFAULT_SONG);
    let switch = SwitchClock::new(Arc::new(WallClock::new()));
    let first = start_audio_output(
        &song,
        soundfont_synth::load_soundfont(Path::new(&a)).unwrap(),
        1.0,
    )
    .expect("Stream A");
    retire_clock(switch.switch_to(first.clock));
    switch.seek(7.25);
    let second = start_audio_output(
        &song,
        soundfont_synth::load_soundfont(Path::new(&b)).unwrap(),
        1.0,
    )
    .expect("Stream B");
    eprintln!("A: {} / B: {}", first.description, second.description);
    retire_clock(switch.switch_to(second.clock));
    std::thread::sleep(Duration::from_millis(600));
    assert!(
        (switch.position() - 7.25).abs() < 1e-6,
        "{}",
        switch.position()
    );
    assert!(!switch.is_playing());
}
