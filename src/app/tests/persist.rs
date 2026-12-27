use super::*;

/// Alles, was pro Song und global gespeichert wird, ist nach Beenden und Neustart wieder
/// da.
#[test]
fn reopening_a_song_after_a_restart_restores_every_setting() {
    let dir = TempDir::new("restore");
    let song = copy_song(&dir, DEFAULT_SONG, "Etüde.mid");
    let mut rt = runtime_with(&dir);
    assert!(rt.state.start_screen);
    open(&mut rt, &song);
    let mix = flipped(&rt.state.mix);
    let target = mix.clone();
    change(&mut rt, move |s| {
        for (i, m) in target.iter().enumerate() {
            if s.mix[i].visible != m.visible {
                s.toggle_visible(i);
            }
            if s.mix[i].audible != m.audible {
                s.toggle_audible(i);
            }
        }
        s.set_speed_pct(60.0);
        s.set_loop(LoopSpan::new(4.0, 8.0), true);
        s.seek(5.5);
        s.show_note_names = false;
        s.toggle_sidebar(WIDE.0);
    });
    assert_eq!(rt.state.mix, mix);

    let mut rt = restart(rt, &dir);
    // Global: gleich beim Start.
    assert!(rt.state.start_screen);
    assert!(!rt.state.show_note_names);
    assert!(rt.find("voices-rail").is_some(), "Seitenleiste bleibt zu");
    assert_eq!(rt.state.recent.len(), 1);
    assert_eq!(rt.state.recent[0].title, "Etüde");
    // Pro Song: beim Öffnen.
    open(&mut rt, &song);
    let s = &rt.state;
    assert!(!s.start_screen);
    assert_eq!(s.mix, mix);
    assert_eq!(s.speed_pct, 60.0);
    assert_eq!(s.clock.speed(), 0.6);
    assert_eq!(s.loop_range, LoopSpan::new(4.0, 8.0));
    assert!(s.loop_on);
    assert_eq!(s.clock.loop_span(), LoopSpan::new(4.0, 8.0));
    assert!(
        (s.clock.position() - 5.5).abs() < 1e-6,
        "{}",
        s.clock.position()
    );
    assert!(rt.find("loop-on").is_some());
}

/// Ein anderer Song dazwischen: Beim Wechsel gehen die Einstellungen des alten Songs mit,
/// der neue bekommt den Vorschlag und behält das Tempo.
#[test]
fn switching_songs_keeps_each_songs_settings() {
    let dir = TempDir::new("switch");
    let a = copy_song(&dir, DEFAULT_SONG, "a.mid");
    let b = copy_song(&dir, FORMAT0_SONG, "b.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &a);
    change(&mut rt, |s| {
        s.set_speed_pct(40.0);
        s.toggle_visible(1);
        s.seek(3.0);
    });
    let a_mix = rt.state.mix.clone();
    open(&mut rt, &b);
    assert_eq!(rt.state.mix, mix::suggest_mix(&rt.state.song.voices));
    assert_eq!(rt.state.speed_pct, 40.0, "unbekannter Song: Tempo bleibt");
    assert_eq!(rt.state.clock.position(), 0.0);
    change(&mut rt, |s| s.set_speed_pct(90.0));
    open(&mut rt, &a);
    assert_eq!(rt.state.mix, a_mix);
    assert_eq!(rt.state.speed_pct, 40.0);
    assert_eq!(rt.state.clock.position(), 3.0);
    open(&mut rt, &b);
    assert_eq!(rt.state.speed_pct, 90.0);
}

/// Umbenannt: Der Hash findet den Song wieder, der Pfad in der Liste zieht nach.
#[test]
fn a_renamed_song_is_recognized_by_its_content() {
    let dir = TempDir::new("rename");
    let old = copy_song(&dir, DEFAULT_SONG, "alt.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &old);
    change(&mut rt, |s| s.set_speed_pct(50.0));
    let new = dir.0.join("Neuer Name.mid");
    std::fs::rename(&old, &new).unwrap();

    let mut rt = restart(rt, &dir);
    assert!(rt.state.recent[0].missing, "alter Pfad fehlt");
    assert!(rt.find("recent-missing-0").is_some());
    open(&mut rt, &new);
    assert_eq!(rt.state.speed_pct, 50.0);
    assert_eq!(rt.state.song_title, "Neuer Name");
    assert_eq!(rt.state.library.songs.len(), 1);
    assert_eq!(rt.state.library.songs[0].path, new);
    assert!(!rt.state.recent[0].missing);
    assert_eq!(rt.state.recent[0].title, "Neuer Name");
}

/// Datei unter demselben Pfad geändert (eine Spur auf einen anderen Kanal gelegt):
/// Stimmen mit derselben Spur und demselben Kanal behalten ihre Auswahl, die neue Stimme
/// bekommt den Vorschlag.
#[test]
fn a_changed_file_restores_matching_voices_and_suggests_new_ones() {
    let dir = TempDir::new("changed");
    let path = copy_song(&dir, DEFAULT_SONG, "Song.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &path);
    let voices = rt.state.song.voices.len();
    let saved = flipped(&rt.state.mix);
    let target = saved.clone();
    change(&mut rt, move |s| {
        for (i, m) in target.iter().enumerate() {
            if s.mix[i].visible != m.visible {
                s.toggle_visible(i);
            }
            if s.mix[i].audible != m.audible {
                s.toggle_audible(i);
            }
        }
    });
    let mut rt = restart(rt, &dir);

    // Letzte Spur (Kanal 4) auf Kanal 6 umlegen: anderer Inhalt, gleiche Spurzahl.
    let bytes = std::fs::read(DEFAULT_SONG).unwrap();
    let mut smf = midly::Smf::parse(&bytes).unwrap();
    let last = smf.tracks.len() - 1;
    for ev in &mut smf.tracks[last] {
        if let midly::TrackEventKind::Midi { channel, .. } = &mut ev.kind {
            *channel = 5.into();
        }
    }
    smf.save(&path).unwrap();

    open(&mut rt, &path);
    let s = &rt.state;
    assert_eq!(s.song.voices.len(), voices);
    assert_eq!(s.library.songs.len(), 1, "umgeschlüsselt, nicht neu");
    let suggested = mix::suggest_mix(&s.song.voices);
    let moved = s.song.voices.iter().position(|v| v.channel == 5).unwrap();
    for i in 0..voices {
        let expected = if i == moved { suggested[i] } else { saved[i] };
        assert_eq!(s.mix[i], expected, "Stimme {i}");
    }
}

/// Gespeichert wird 1 s nach der letzten Änderung, nicht während der Wiedergabe (die
/// Position zählt erst wieder bei Pause).
#[test]
fn saving_waits_one_second_after_the_last_change() {
    let dir = TempDir::new("debounce");
    let song = copy_song(&dir, DEFAULT_SONG, "s.mid");
    let file = dir.store().file();
    let mut rt = runtime_with(&dir);
    open(&mut rt, &song);
    rt.frame(0.5);
    assert!(!file.exists(), "noch nicht nach 0,5 s");
    rt.frame(0.6);
    assert!(file.exists(), "nach 1 s geschrieben");
    let first = saved_text(&dir);

    change(&mut rt, |s| s.set_speed_pct(70.0));
    rt.frame(0.6);
    change(&mut rt, |s| s.set_speed_pct(60.0)); // verschiebt die Frist
    rt.frame(0.6);
    assert_eq!(saved_text(&dir), first, "Frist läuft noch");
    rt.frame(0.5);
    let second = saved_text(&dir);
    assert!(second.contains("\"speed_pct\": 60"), "{second}");
    assert!(!second.contains("\"speed_pct\": 70"));

    change(&mut rt, |s| s.toggle_play());
    for _ in 0..180 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(saved_text(&dir), second, "Wiedergabe schreibt nicht");
    change(&mut rt, |s| s.toggle_play());
    rt.frame(1.1);
    let paused = library_file::from_json(&saved_text(&dir)).unwrap();
    let position = paused.songs[0].settings.as_ref().unwrap().position_s;
    assert!(
        (position - rt.state.clock.position()).abs() < 1e-3,
        "{position}"
    );
    assert!(position > 1.0, "{position}");
}

/// Beenden mitten in der Wiedergabe: Die aktuelle Position wird mitgespeichert.
#[test]
fn quitting_while_playing_saves_the_position() {
    let dir = TempDir::new("quit");
    let song = copy_song(&dir, DEFAULT_SONG, "s.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &song);
    change(&mut rt, |s| s.toggle_play());
    for _ in 0..120 {
        rt.frame(1.0 / 60.0);
    }
    let at = rt.state.clock.position();
    assert!(at > 1.5);
    let mut rt = restart(rt, &dir);
    open(&mut rt, &song);
    assert!((rt.state.clock.position() - at).abs() < 1e-3);
    assert!(!rt.state.clock.is_playing());
}

/// Startbildschirm: neueste zuerst, fehlende ausgegraut mit Entfernen, Klick öffnet.
#[test]
fn the_start_screen_lists_recent_songs_and_opens_them() {
    let dir = TempDir::new("start");
    let song = copy_song(&dir, DEFAULT_SONG, "Etüde.mid");
    let gone = dir.0.join("Weg.mid");
    let now = unix_now();
    let mut lib = Library::default();
    let key = library_file::song_key(&std::fs::read(&song).unwrap());
    lib.open(&key, &song, "Etüde", 24.0, now - 3 * 86_400);
    lib.open(&SongKey("weg".into()), &gone, "Weg", 2.0, now - 60);
    dir.store().save(&lib).unwrap();

    let mut rt = runtime_with(&dir);
    assert!(rt.find("start-screen").is_some());
    assert!(rt.find("roll").is_none());
    assert_eq!(rt.state.song_title, START_TITLE);
    let titles: Vec<&str> = rt.state.recent.iter().map(|r| r.title.as_str()).collect();
    assert_eq!(titles, ["Weg", "Etüde"]);
    assert_eq!(
        rt.state.recent[1].detail,
        "0:24 · zuletzt geübt vor 3 Tagen"
    );
    assert!(rt.find("recent-missing-0").is_some());
    assert!(rt.find("recent-remove-1").is_none());

    // Ein Klick auf den fehlenden Song tut nichts, Entfernen nimmt ihn aus der Liste.
    click(&mut rt, "recent-0");
    assert!(rt.state.start_screen);
    click(&mut rt, "recent-remove-0");
    assert_eq!(rt.state.recent.len(), 1);
    assert_eq!(rt.state.library.songs.len(), 2, "Einstellungen bleiben");

    click(&mut rt, "recent-0");
    assert!(!rt.state.start_screen);
    assert_eq!(rt.state.song_title, "Etüde");
    assert!(rt.find("roll").is_some());
    assert!(rt.find("start-screen").is_none());
}

#[test]
fn the_start_screen_has_an_open_button_and_drop() {
    let dir = TempDir::new("start-open");
    let mut rt = runtime_with(&dir);
    // Leere Bibliothek: Erster Start (Schritt 14) mit „Datei auswählen…“ statt der Liste.
    assert!(rt.find("welcome").is_some());
    assert!(rt.find("start-screen").is_none());
    click(&mut rt, "welcome-open");
    rt.resolve_file_dialog_files(Some(vec![FORMAT0_SONG.into()]))
        .unwrap();
    rt.frame(0.0);
    assert!(!rt.state.start_screen);
    assert_eq!(rt.state.song_title, "test-format0");
    assert_eq!(rt.state.recent.len(), 1);

    let mut rt = restart(rt, &dir);
    assert!(rt.find("welcome").is_none(), "Bibliothek nicht mehr leer");
    assert!(rt.find("drop-hint").is_some());
    let root = rt.find("start-screen");
    rt.drop_files(vec![DEFAULT_SONG.into()], root);
    rt.frame(0.0);
    rt.frame(0.0);
    assert_eq!(rt.state.song_title, "test");
    assert_eq!(rt.state.recent.len(), 2);
}

/// Ein nicht lesbarer Song lässt den Startbildschirm stehen, mit Hinweis.
#[test]
fn an_unreadable_song_keeps_the_start_screen() {
    let dir = TempDir::new("start-bad");
    let bad = dir.0.join("kaputt.mid");
    std::fs::write(&bad, b"kein MIDI").unwrap();
    let mut rt = runtime_with(&dir);
    open(&mut rt, &bad);
    assert!(rt.state.start_screen);
    assert!(rt.find("song-notice").is_some());
    assert!(rt.state.recent.is_empty());
}

/// Menü Ablage → Zuletzt geöffnet: derselbe Inhalt, Einträge öffnen, „Liste leeren“ leert.
#[test]
fn the_recent_menu_opens_songs_and_clears_the_list() {
    let dir = TempDir::new("menu");
    let a = copy_song(&dir, DEFAULT_SONG, "a.mid");
    let b = copy_song(&dir, FORMAT0_SONG, "b.mid");
    let mut rt = runtime_with(&dir);
    open(&mut rt, &a);
    open(&mut rt, &b);
    let items = menu::items(&crate::i18n::DE, &rt.state.recent);
    let recent = items[1].children().unwrap().to_vec();
    assert_eq!(recent.len(), rt.state.recent.len() + 2);
    let open_a = recent.iter().find(|i| i.title() == "a").unwrap().clone();
    rt.update(move |s, tx| {
        assert!(open_a.invoke(s, tx));
    });
    rt.frame(0.0);
    assert_eq!(rt.state.song_title, "a");
    let clear = recent.last().unwrap().clone();
    assert_eq!(clear.title(), crate::i18n::DE.menus.clear_list);
    rt.update(move |s, tx| {
        assert!(clear.invoke(s, tx));
    });
    rt.frame(0.0);
    assert!(rt.state.recent.is_empty());
    assert_eq!(rt.state.library.songs.len(), 2);
    rt.frame(1.1);
    let saved = library_file::from_json(&saved_text(&dir)).unwrap();
    assert!(saved.recent(10).is_empty());
    assert_eq!(saved.songs.len(), 2);
}

/// Kaputte Bibliothek: gesichert, Hinweis, die App läuft leer weiter und speichert neu.
#[test]
fn a_broken_library_is_backed_up_with_a_notice() {
    let dir = TempDir::new("broken-start");
    std::fs::write(dir.store().file(), "{ kaputt").unwrap();
    let mut rt = runtime_with(&dir);
    assert!(rt.find("library-notice").is_some());
    let notice = rt.state.library_notice.clone().unwrap();
    assert!(notice.contains("library.json.bak"), "{notice}");
    assert!(dir.store().backup().exists());
    assert!(rt.state.recent.is_empty());
    open(&mut rt, Path::new(DEFAULT_SONG));
    rt.frame(1.1);
    assert_eq!(
        library_file::from_json(&saved_text(&dir))
            .unwrap()
            .songs
            .len(),
        1
    );
}

/// Scheitert das Schreiben, erscheint ein Hinweis; klappt es wieder, verschwindet er.
#[cfg(unix)]
#[test]
fn a_failed_save_shows_a_notice_until_it_works_again() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new("save-fails");
    let mut rt = runtime_with(&dir);
    std::fs::set_permissions(&dir.0, std::fs::Permissions::from_mode(0o555)).unwrap();
    open(&mut rt, Path::new(DEFAULT_SONG));
    rt.frame(1.1);
    rt.frame(0.0);
    let failed = rt.find("library-notice").is_some();
    std::fs::set_permissions(&dir.0, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(failed);
    change(&mut rt, |s| s.set_speed_pct(80.0));
    rt.frame(1.1);
    rt.frame(0.0);
    assert!(rt.find("library-notice").is_none());
}
