use super::*;

/// test.mid hat kein Klavier (keine Program Changes): Vorschlag = Melodie sichtbar, der
/// Rest hörbar. Die Klaviatur folgt den sichtbaren Stimmen.
#[test]
fn keyboard_follows_the_visible_voices() {
    let mut s = test_state();
    assert_eq!(
        s.mix,
        vec![
            VoiceMix::SHOWN,
            VoiceMix::HEARD,
            VoiceMix::HEARD,
            VoiceMix::HEARD
        ]
    );
    assert!(s.notes.iter().all(|n| n.voice == 0));
    assert_eq!((s.timeline.range.first, s.timeline.range.last), (60, 95));

    s.apply_preset(Preset::All);
    assert!(s.notes.iter().all(|n| s.timeline.range.contains(n.midi)));
    assert_eq!(s.notes.len(), 37);
    // Bass unterhalb von C4 und C6 oberhalb von H5 sind jetzt dabei.
    assert!(s.timeline.range.first < 60 && s.timeline.range.last > 83);
    assert_eq!(s.live.key_glow.len(), s.timeline.range.len());
}

/// Ein Schalter während der Wiedergabe: Die View darf neu bauen, aber die Uhr läuft weiter,
/// und die neue Roll steht sofort an der aktuellen Position (nicht einen Frame bei 0).
#[test]
fn toggling_a_voice_while_playing_keeps_the_position() {
    let mut rt = runtime();
    rt.state.toggle_play();
    for _ in 0..120 {
        rt.frame(1.0 / 120.0);
    }
    let before = rt.state.clock.position();
    click(&mut rt, "see-1"); // Accompaniment einblenden
    assert!(rt.state.mix[1].visible);
    assert!(rt.state.clock.is_playing(), "läuft weiter");
    let pos = rt.state.clock.position();
    assert!((pos - before).abs() < 1e-9, "{before} → {pos}");
    let expected = pos as f32 * PX_PER_SECOND;
    let offset = rt.state.live.roll_offset.get()[1];
    assert!(
        (offset - expected).abs() < 1.0,
        "Roll bei {offset}, erwartet {expected}"
    );
    assert!(
        rt.state.timeline.range.first < 60,
        "Bass jetzt auf der Klaviatur"
    );
    rt.frame(1.0 / 120.0);
    assert!(rt.state.clock.position() > pos);
}

#[test]
fn sidebar_switches_and_presets() {
    let mut rt = runtime();
    click(&mut rt, "hear-1");
    assert!(!rt.state.mix[1].audible);
    click(&mut rt, "preset-all");
    assert!(rt.state.mix.iter().all(|m| m.visible && m.audible));
    click(&mut rt, "preset-piano"); // kein Klavier: Melodie
    assert_eq!(
        rt.state.mix,
        vec![VoiceMix::SHOWN, VoiceMix::OFF, VoiceMix::OFF, VoiceMix::OFF]
    );
    click(&mut rt, "voices-toggle");
    assert!(rt.find("voices").is_none(), "Seitenleiste eingeklappt");
    click(&mut rt, "voices-toggle");
    assert!(rt.find("voices").is_some());
}

#[test]
fn sidebar_choice_holds_until_the_window_crosses_1100() {
    assert!(sidebar_open(1440.0, None));
    assert!(!sidebar_open(1099.0, None));
    let closed_wide = Some(SidebarChoice {
        open: false,
        narrow: false,
    });
    assert!(!sidebar_open(1440.0, closed_wide));
    assert!(!sidebar_open(960.0, closed_wide), "schmal: Automatik = zu");
    let open_narrow = Some(SidebarChoice {
        open: true,
        narrow: true,
    });
    assert!(sidebar_open(960.0, open_narrow));
    assert!(
        sidebar_open(1440.0, open_narrow),
        "breit: Automatik = offen"
    );
}

/// Fenster von breit nach schmal ziehen: Die Seitenleiste klappt von selbst zu (Leiste mit
/// Farbpunkten bleibt), lässt sich schmal von Hand öffnen und klappt bei breit wieder auf.
#[test]
fn sidebar_collapses_automatically_in_a_narrow_window() {
    let mut rt = runtime();
    assert!(rt.find("voices").is_some(), "breit: offen");
    assert!(rt.find("voices-rail").is_none());

    rt.set_viewport(NARROW, 1.0);
    rt.frame(0.0);
    assert!(rt.find("voices").is_none(), "schmal: eingeklappt");
    assert!(rt.find("voices-rail").is_some());
    assert!(
        rt.find("rail-dot-0").is_some(),
        "Farbpunkt der sichtbaren Stimme"
    );
    assert!(rt.find("rail-dot-1").is_none(), "nur sichtbare Stimmen");
    let w = rect(&rt, "voices-rail")[2];
    assert!((w - style::SIDEBAR_COLLAPSED_W).abs() < 0.5, "{w}");

    click(&mut rt, "voices-expand");
    assert!(rt.find("voices").is_some(), "von Hand geöffnet");
    rt.set_viewport((1000.0, 640.0), 1.0);
    rt.frame(0.0);
    assert!(rt.find("voices").is_some(), "bleibt offen, solange schmal");
    rt.set_viewport(WIDE, 1.0);
    rt.frame(0.0);
    assert!(rt.find("voices").is_some());
    rt.set_viewport(NARROW, 1.0);
    rt.frame(0.0);
    assert!(rt.find("voices").is_none(), "wieder schmal: wieder zu");

    // Breit von Hand zugeklappt, nach schmal und zurück: wieder offen (Wahl vergessen).
    rt.set_viewport(WIDE, 1.0);
    rt.frame(0.0);
    click(&mut rt, "voices-toggle");
    assert!(rt.find("voices").is_none(), "breit von Hand zu");
    rt.set_viewport(NARROW, 1.0);
    rt.frame(0.0);
    rt.set_viewport(WIDE, 1.0);
    rt.frame(0.0);
    assert!(rt.find("voices").is_some(), "Automatik nach dem Überqueren");
}

/// Ampel: Ihr Platz bleibt frei (vor „Öffnen“), die Wiedergabe-Gruppe bleibt in der
/// Fenstermitte, die Leiste zieht das Fenster. Im Vollbild (keine Ampel) fällt der Platz weg.
#[test]
fn toolbar_leaves_room_for_the_traffic_lights() {
    let mut rt = runtime();
    let center = |rt: &Runtime<State>| {
        let r = rect(rt, "transport");
        r[0] + r[2] * 0.5
    };
    // macOS-Layout (natives Menü, kein Menü-Knopf), auf jedem System.
    rt.update(|s, _| s.native_menu = true);
    // Wie macOS sie in einer 52-pt-Leiste meldet: rechte Kante des Zoom-Knopfs.
    rt.set_chrome_insets(rune::ChromeInsets::new(70.0, 0.0, style::TOOLBAR_H));
    rt.frame(0.0);
    let open = rect(&rt, "open");
    assert!(
        (open[0] - (70.0 + style::TRAFFIC_LIGHT_GAP)).abs() < 0.5,
        "{open:?}"
    );
    assert!(
        (center(&rt) - WIDE.0 * 0.5).abs() < 0.5,
        "Mitte {}",
        center(&rt)
    );
    let toolbar = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("toolbar"))
        .expect("toolbar");
    assert!((toolbar.rect[3] - style::TOOLBAR_H).abs() < 0.5);

    // Vollbild: keine Ampel, kein Freiraum.
    rt.set_chrome_insets(rune::ChromeInsets::new(0.0, 0.0, style::TOOLBAR_H));
    rt.frame(0.0);
    assert!((rect(&rt, "open")[0] - style::TOOLBAR_PX).abs() < 0.5);
    assert!((center(&rt) - WIDE.0 * 0.5).abs() < 0.5);
    // Vollbild, Maus oben: macOS blendet Menü- und Titelleiste ein, die Leiste rückt darunter.
    rt.set_chrome_insets(rune::ChromeInsets::new(0.0, 0.0, style::TOOLBAR_H).with_top(32.0));
    rt.frame(0.0);
    assert!((rect(&rt, "toolbar")[1] - 32.0).abs() < 0.5);
    let roll = rect(&rt, "roll");
    let keyboard = rect(&rt, "keyboard");
    assert!(
        keyboard[1] + keyboard[3] <= WIDE.1 + 0.5,
        "Klaviatur bleibt im Fenster"
    );
    assert!(roll[1] > 32.0 + style::TOOLBAR_H);
}

/// Die Stimmenliste scrollt, wenn sie nicht in die Seitenleiste passt.
#[test]
fn voice_list_scrolls() {
    let mut rt = runtime();
    rt.set_viewport((1440.0, 320.0), 1.0);
    rt.frame(0.0);
    let panel = rect(&rt, "voice-scroll");
    let bottom = |r: [f32; 4]| r[1] + r[3];
    let last = rect(&rt, "voice-3");
    assert!(
        bottom(last) > bottom(panel) + 1.0,
        "letzte Zeile ragt heraus"
    );
    let (x, y) = (panel[0] + panel[2] * 0.5, panel[1] + panel[3] * 0.5);
    rt.wheel(x, y, -200.0);
    for _ in 0..60 {
        rt.frame(1.0 / 60.0);
    }
    // `elements()` meldet Layout-Rects ohne Scroll-Versatz; der Versatz steht am Container.
    let (_, dy) = rt.scroll_offset_f64("voice-scroll").expect("scrollt");
    let overflow = f64::from(bottom(last) - bottom(panel));
    assert!(dy > 1.0, "gescrollt: {dy}");
    assert!(
        dy <= overflow + 20.0,
        "höchstens bis zur letzten Zeile (+ Innenabstand): {dy} / {overflow}"
    );
}

/// Neuer Song (Dialog): Wiedergabe stoppt, Position 0, neuer Vorschlag.
#[test]
fn open_dialog_loads_a_song_and_resets() {
    let mut rt = runtime();
    rt.state.toggle_play();
    for _ in 0..60 {
        rt.frame(1.0 / 60.0);
    }
    click(&mut rt, "open");
    let (_, options) = rt.file_dialog().expect("Dialog offen");
    assert_eq!(options.filters[0].1, vec!["mid", "midi"]);
    rt.resolve_file_dialog_files(Some(vec![FORMAT0_SONG.into()]))
        .unwrap();
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.song_title, "test-format0");
    assert!(!rt.state.clock.is_playing());
    assert_eq!(rt.state.clock.position(), 0.0);
    assert_eq!(rt.state.song.voices.len(), 4);
    assert_eq!(
        rt.state.mix,
        mix::suggest_mix(&rt.state.song.voices),
        "neuer Vorschlag"
    );
    assert_eq!(rt.state.live.roll_offset.get(), [0.0, 0.0]);
    assert!(rt.find("hear-3").is_some(), "Liste zeigt die neuen Stimmen");
}

#[test]
fn dropping_a_midi_file_opens_it_and_other_files_are_ignored() {
    let mut rt = runtime();
    let at = rt.find("roll");
    rt.drop_files(vec!["/tmp/bild.png".into()], at);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.song_title, "test");
    rt.drop_files(vec![FORMAT0_SONG.into()], at);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.song_title, "test-format0");
}

/// Finder „Öffnen mit“ / Doppelklick (`App::on_open_files`): die erste MIDI-Datei gilt,
/// andere Dateien werden übersprungen, ohne MIDI-Datei bleibt der Song.
#[test]
fn files_opened_with_the_app_load_the_first_midi_file() {
    let mut rt = runtime();
    rt.update(|s, tx| on_open_files(s, &["/tmp/bild.png".into()], tx));
    assert_eq!(rt.state.song_title, "test");
    assert!(rt.state.song_notice.is_none());
    let files: Vec<PathBuf> = vec!["/tmp/notiz.txt".into(), FORMAT0_SONG.into()];
    rt.update(|s, tx| on_open_files(s, &files, tx));
    assert_eq!(rt.state.song_title, "test-format0");
    assert!(rt.find("hear-3").is_some(), "Liste zeigt die neuen Stimmen");
}

#[test]
fn first_midi_ignores_case_and_other_extensions() {
    let files: Vec<PathBuf> = vec!["a.txt".into(), "b.MIDI".into(), "c.mid".into()];
    assert_eq!(first_midi(&files), Some(Path::new("b.MIDI")));
    assert_eq!(first_midi(&["midi".into()]), None);
}

#[test]
fn unreadable_file_keeps_the_old_song_with_a_notice() {
    let mut rt = runtime();
    rt.update(|s, _| s.open_song(Path::new("/nicht/da.mid")));
    rt.frame(0.0);
    assert_eq!(rt.state.song_title, "test");
    assert!(rt.find("song-notice").is_some());
    assert!(
        rt.state
            .song_notice
            .as_deref()
            .is_some_and(|n| n.starts_with("da nicht geöffnet"))
    );
}

/// Wiedergabe baut die View nie neu (Schritt 17 Teil 3): Roll, Tasten und Zeit laufen über
/// die Live-Bindings, die Noten des nächsten Abschnitts mountet Rune über `virtual_items`.
#[test]
fn playback_never_rebuilds_the_view() {
    let mut rt = runtime();
    let span = roll_window(&rt).span_s;
    assert!(span > 2.0, "ein Abschnitt = sichtbare Roll ({span} s)");
    rt.state.toggle_play();
    rt.frame(1.0 / 120.0);
    let changes = frames_without_rebuild(&mut rt, 240, 1.0 / 120.0);
    assert_eq!(changes, 0, "in den ersten 2 s keine Grenze");
    let pos = rt.state.clock.position();
    assert!((pos - 2.0).abs() < 0.05, "position {pos}");
    assert!(rt.state.live.roll_offset.get()[1] > 200.0);
    // Fast der ganze Song (bis 23 s von 24; am Ende baut der Play-Button neu): über alle
    // Abschnittsgrenzen ohne Neubau.
    let changes = frames_without_rebuild(&mut rt, 60 * 21, 1.0 / 60.0);
    let expected = (rt.state.clock.position() / span).floor() as u32;
    assert!(expected >= 3, "mehrere Grenzen");
    assert_eq!(changes, expected, "jede Grenze wechselt den Ausschnitt");
}

/// Gemountet sind nur die Noten um die Position; ein Seek holt die dortigen Noten, auch
/// pausiert, und das Tempo ändert daran nichts. Nichts davon baut `view` neu.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn the_roll_mounts_only_the_notes_near_the_position() {
    // Das Klavier-Solo: lang genug für mehrere Abschnitte (test.mid zeigt nur bis 12,5 s).
    let mut rt = super::hands::piano_runtime();
    // Die erste Note ab `at`.
    let near = |rt: &Runtime<State>, at: f32| {
        rt.state
            .notes
            .iter()
            .position(|n| n.start >= at)
            .map(|i| format!("note-{i}"))
            .unwrap()
    };
    let span = roll_window(&rt).span_s as f32;
    let first = near(&rt, 0.5);
    // Drei Abschnitte weiter: sicher außerhalb (gemountet sind zwei und ein halber).
    let late_at = 3.0 * span;
    let late = near(&rt, late_at);
    assert!(rt.find(&first).is_some());
    assert!(rt.find(&late).is_none(), "weit weg: nicht im Baum");
    let all = rt.state.notes.len();
    let count = mounted(&rt, "note-").len();
    assert!(count < all, "{count} von {all}");
    assert_mounted_as_the_window_says(&rt);
    // Seek, pausiert: der Seek selbst baut neu (Bedienung), danach nichts mehr.
    rt.update(|s, _| s.seek(f64::from(late_at)));
    rt.frame(0.0);
    assert!(rt.find(&late).is_some(), "nach dem Seek da");
    assert!(rt.find(&first).is_none());
    frames_without_rebuild(&mut rt, 10, 1.0 / 60.0);
    // Halbes Tempo: die Noten folgen der Song-Zeit, über Grenzen ohne Neubau.
    rt.update(|s, _| {
        s.seek(1.0);
        s.set_speed_pct(50.0);
        s.toggle_play();
    });
    rt.frame(0.0);
    let span = roll_window(&rt).span_s;
    let changes = frames_without_rebuild(&mut rt, 60 * 12, 1.0 / 60.0);
    let pos = rt.state.clock.position();
    assert!((pos - 7.0).abs() < 0.1, "halbes Tempo: {pos}");
    assert_eq!(
        changes,
        ((pos / span).floor() - (1.0 / span).floor()) as u32
    );
}

/// Ein Seek von außen (Taste, Sprung um einen Takt) während der Wiedergabe: Die Noten an der
/// neuen Stelle sind im selben Frame da.
#[test]
#[cfg_attr(
    not(private_midi),
    ignore = "private MIDI-Datei, nur mit MYPIANO_PRIVATE_MIDI=1"
)]
fn a_seek_during_playback_mounts_the_new_place_at_once() {
    let mut rt = super::hands::piano_runtime();
    rt.state.toggle_play();
    rt.frame(1.0 / 60.0);
    let span = roll_window(&rt).span_s;
    frames_without_rebuild(&mut rt, 30, 1.0 / 60.0);
    let before = roll_window(&rt);
    // Direkt auf der Uhr: ohne `update`, also ohne Neubau. Der Helfer prüft gleich im ersten
    // Frame, dass die Noten dort gemountet sind.
    rt.state.clock.seek(3.0 * span);
    assert_ne!(roll_window(&rt), before);
    let changes = frames_without_rebuild(&mut rt, 30, 1.0 / 60.0);
    assert_eq!(changes, 0, "danach im neuen Abschnitt");
}

/// Loop über mehrere Abschnitte: Der Sprung zurück zum Anfang baut nicht neu, und die Noten
/// am Loop-Anfang sind schon vorher gemountet (kein Bild ohne Noten beim Sprung).
#[test]
fn a_loop_jump_keeps_the_view_and_its_start_is_already_mounted() {
    let mut rt = runtime();
    let span = roll_window(&rt).span_s;
    let (a, b) = (1.0, 1.0 + 3.0 * span);
    rt.update(|s, _| {
        s.set_loop(LoopSpan::new(a, b), true);
        s.seek(b - 0.5);
        s.toggle_play();
    });
    rt.frame(0.0);
    let at_a = rt
        .state
        .notes
        .iter()
        .position(|n| f64::from(n.start) >= a)
        .unwrap();
    assert!(
        rt.find(&format!("note-{at_a}")).is_some(),
        "Loop-Anfang vorab gemountet"
    );
    let changes = frames_without_rebuild(&mut rt, 60, 1.0 / 60.0);
    assert!(rt.state.clock.position() < b, "zurückgesprungen");
    assert_eq!(changes, 1, "ein Ausschnittswechsel beim Sprung");
    assert!(rt.find(&format!("note-{at_a}")).is_some());
}

/// Über einen Akkordwechsel spielen (C → Am bei 18 s in test.mid): Die Texte wechseln über
/// die Live-Bindings, `view()` läuft nicht. Die Akkorde kommen aus der ausgeblendeten Stimme
/// „Chords“.
#[test]
fn chords_change_during_playback_without_rebuilding_the_view() {
    let mut rt = runtime();
    assert!(!rt.state.mix[3].visible, "Akkord-Stimme ist ausgeblendet");
    assert!(rt.find("chord").is_some() && rt.find("next-chord").is_some());
    assert_eq!(&*rt.state.live.chord.get(), "");
    assert_eq!(
        &*rt.state.live.next_chord.get(),
        "C",
        "vorab der erste Akkord"
    );

    rt.update(|s, _| s.seek(17.5));
    rt.frame(0.0);
    assert_eq!(&*rt.state.live.chord.get(), "C");
    assert_eq!(&*rt.state.live.next_chord.get(), "Am");
    rt.state.toggle_play();
    rt.frame(1.0 / 120.0);
    frames_without_rebuild(&mut rt, 120, 1.0 / 120.0);
    assert!(rt.state.clock.position() > 18.0);
    assert_eq!(&*rt.state.live.chord.get(), "Am");
    assert_eq!(&*rt.state.live.next_chord.get(), "F");
}

/// Ein Sichtbarkeits-Schalter rechnet die Akkorde nicht neu (geteilt, unabhängig von `mix`).
#[test]
fn toggling_visibility_keeps_the_chord_timeline() {
    let mut s = test_state();
    let before = s.chords.clone();
    s.apply_preset(Preset::All);
    assert!(Arc::ptr_eq(&before, &s.chords));
    assert!(Arc::ptr_eq(&before, &s.timeline.chords));
    assert_eq!(s.chords.spans.len(), 4);
}

#[test]
fn speed_slows_down_the_position() {
    let mut rt = runtime();
    rt.state.set_speed_pct(50.0);
    rt.state.toggle_play();
    for _ in 0..240 {
        rt.frame(1.0 / 120.0);
    }
    let pos = rt.state.clock.position();
    assert!((pos - 1.0).abs() < 0.05, "position {pos}");
}

#[test]
fn space_toggles_play_and_rewind_returns_to_start() {
    let mut rt = runtime();
    rt.key(space());
    rt.frame(0.0);
    assert!(rt.state.clock.is_playing());
    rt.state.seek(3.0);
    rt.state.rewind();
    assert_eq!(rt.state.clock.position(), 0.0);
}

/// Hat ein Button den Fokus, würde Rune die Leertaste an ihn geben. `on_key_capture` fängt
/// sie vorher ab: Play/Pause schaltet, der Button wird nicht gedrückt.
#[test]
fn space_plays_even_when_a_button_has_focus() {
    let mut rt = runtime();
    click(&mut rt, "view-menu"); // fokussiert den Button und öffnet das Menü „Aa“
    assert_eq!(focused(&rt).as_deref(), Some("view-menu"));
    assert!(rt.popup_menu().is_some());
    rt.resolve_popup(None).unwrap();
    rt.frame(0.0);

    rt.key(space());
    rt.frame(0.0);
    assert!(rt.state.clock.is_playing(), "space started playback");
    assert!(
        rt.popup_menu().is_none(),
        "space did not press the focused button"
    );

    rt.key(space());
    rt.frame(0.0);
    assert!(!rt.state.clock.is_playing());
    assert_eq!(focused(&rt).as_deref(), Some("view-menu"), "focus stays");
}

/// Bis die SoundFont geladen ist: Wanduhr und „Lädt Klänge…“. Fehlt sie: stumm weiter,
/// Grund als Hinweis.
#[test]
fn missing_audio_shows_a_notice_and_still_plays() {
    let mut rt = window_runtime();
    assert_eq!(notice(&rt).as_deref(), Some(crate::i18n::DE.sound.loading));
    rt.state.toggle_play();
    rt.state
        .install_clock(Err("keine SoundFont (*.sf2) in /x".into()));
    rt.frame(0.0);
    let text = notice(&rt).expect("Hinweis sichtbar");
    assert!(text.starts_with("Ohne Ton: keine SoundFont"), "{text}");
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert!(rt.state.clock.is_playing());
    assert!(rt.state.clock.position() > 0.0);

    let rt = runtime();
    assert!(rt.find("audio-notice").is_none(), "headless: kein Hinweis");
}

/// Ist der Ton geladen, übernimmt die Audio-Uhr an derselben Stelle, und der Hinweis geht.
#[test]
fn loaded_audio_takes_over_without_a_jump() {
    let mut rt = window_runtime();
    rt.state.set_speed_pct(50.0);
    rt.state.toggle_play();
    std::thread::sleep(std::time::Duration::from_millis(40));
    let audio = Arc::new(VirtualClock::new());
    let before = rt.state.clock.position();
    rt.state.install_clock(Ok(audio.clone()));
    let after = rt.state.clock.position();
    assert!(
        after >= before && after - before < 0.01,
        "{before} → {after}"
    );
    assert!(audio.is_playing(), "läuft auf der Audio-Uhr weiter");
    assert_eq!(audio.speed(), 0.5);
    rt.frame(0.0);
    assert_eq!(notice(&rt), None);
}

/// Echtes Laden im Hintergrund: Ohne SoundFont kommt das Ergebnis über `poll` an.
#[test]
fn background_loading_reports_back_through_poll() {
    let mut rt = window_runtime();
    rt.state.start_audio_loading(None);
    assert!(rt.state.audio_load.is_some());
    let mut done = false;
    for _ in 0..200 {
        rt.frame(0.01);
        if rt.state.audio_load.is_none() {
            done = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(done, "Laden kam nicht zurück");
    // Mit SoundFont auf diesem Rechner gibt es Ton, sonst den Grund.
    let notice = rt.state.audio_notice.clone();
    assert!(
        notice.is_none() || notice.as_deref().is_some_and(|n| n.starts_with("Ohne Ton")),
        "{notice:?}"
    );
}

/// Hörbar-Schalter und Lautstärken gehen als Gain an die Audio-Uhr, auch die, die schon vor
/// dem Laden der SoundFont gestellt wurden (nur Stimmen, die nicht mit 100 % spielen). Nicht
/// sichtbare Stimmen spielen standardmäßig mit 50 %.
#[test]
fn audible_switches_reach_the_audio_clock() {
    let mut rt = window_runtime();
    rt.state.toggle_audible(2); // noch Wanduhr: wirkungslos, aber gemerkt
    let audio = gain_clock();
    rt.state.install_clock(Ok(audio.clone()));
    assert_eq!(
        *audio.gains.lock().unwrap(),
        vec![(1, 0.5), (2, 0.0), (3, 0.5)]
    );
    rt.state.toggle_audible(1);
    rt.state.toggle_audible(2);
    rt.state.apply_preset(Preset::Melody); // 1 wieder hörbar, 2 schon mit 50 %
    rt.state.set_voice_volume(0, 72.0);
    assert_eq!(
        audio.gains.lock().unwrap()[3..],
        [(1, 0.0), (2, 0.5), (1, 0.5), (0, 0.72)]
    );
}

/// Neuer Song im Fenster: Die alte Audio-Uhr (alter Song) wird abgelöst und spielt nicht
/// weiter; bis der neue Stream läuft, ist es still (Wanduhr).
#[test]
fn a_new_song_retires_the_old_audio_clock() {
    let mut rt = window_runtime();
    let old = gain_clock();
    rt.state.install_clock(Ok(old.clone()));
    rt.state.toggle_play();
    assert!(old.is_playing());
    rt.state.open_song(Path::new(FORMAT0_SONG));
    assert!(!old.is_playing(), "alter Song angehalten");
    rt.state.toggle_play();
    assert!(rt.state.clock.is_playing());
    assert!(!old.is_playing(), "Play geht an die neue Uhr");
    assert!(rt.state.audio_load.is_some(), "neuer Stream lädt");
}

/// Finder-Doppelklick startet die App: Die Datei kommt (`on_open_files`) vor `setup`. Dann
/// lädt erst `setup` (mit Waker), nicht schon `open_song` ohne Waker und doppelt.
#[test]
fn a_song_opened_before_setup_leaves_loading_to_setup() {
    let mut s = State::new(load_song(DEFAULT_SONG), "test".into(), false);
    s.open_song(Path::new(FORMAT0_SONG));
    assert_eq!(s.song_title, "test-format0");
    assert!(s.audio_load.is_none());
}
