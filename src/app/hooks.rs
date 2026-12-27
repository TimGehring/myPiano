//! Rune-Einstiegspunkte: Startzustand, `setup`, `poll`, Beenden, Dateien, Tasten.

use super::*;

/// Wert eines eigenen Arguments (`--name WERT`), Runes eigene Flags sind schon heraus.
pub(crate) fn arg_value(name: &str) -> Option<String> {
    let args = rune::extra_args();
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

pub(crate) fn has_flag(name: &str) -> bool {
    rune::extra_args().iter().any(|a| a == name)
}

/// `App::on_open_files`: Finder-Doppelklick, „Öffnen mit“, Datei aufs Dock-Symbol oder
/// `open -a myPiano x.mid`. Kommt beim Start (vor dem ersten Frame) und, wenn die App schon
/// läuft, ins offene Fenster. Es gilt die erste MIDI-Datei, andere werden ignoriert.
pub(crate) fn on_open_files(s: &mut State, files: &[PathBuf], _: &mut Tx) {
    match first_midi(files) {
        Some(path) => s.open_song(path),
        None => eprintln!("Öffnen: keine MIDI-Datei unter {files:?}"),
    }
}

/// `App::on_open_args` (Windows, Linux): Ein zweiter Start (Doppelklick im Explorer, während
/// myPiano läuft) reicht seine Argumente über `rune::single_instance` hierher. Relative Pfade
/// gelten zum Arbeitsordner des zweiten Prozesses. Weiter wie [`on_open_files`]; ohne Datei
/// (zweiter Start ohne Argument) nichts, Rune holt das Fenster dann selbst nach vorn.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn on_open_args(s: &mut State, launch: rune::LaunchArgs, tx: &mut Tx) {
    let files = launch_files(&launch);
    if !files.is_empty() {
        on_open_files(s, &files, tx);
    }
}

/// Die Argumente eines zweiten Starts als Pfade, relative zum Arbeitsordner aufgelöst.
fn launch_files(launch: &rune::LaunchArgs) -> Vec<PathBuf> {
    launch
        .args
        .iter()
        .filter(|a| !a.to_string_lossy().starts_with('-'))
        .map(|a| match &launch.cwd {
            Some(cwd) => cwd.join(a),
            None => PathBuf::from(a),
        })
        .collect()
}

/// Erste Datei mit Endung `.mid`/`.midi` (ohne Groß-/Kleinschreibung).
pub(crate) fn first_midi(files: &[PathBuf]) -> Option<&Path> {
    files.iter().map(PathBuf::as_path).find(|p| {
        p.extension()
            .is_some_and(|ext| MIDI_EXTENSIONS.iter().any(|m| ext.eq_ignore_ascii_case(m)))
    })
}

/// Song für Tests (ohne Bibliothek); nicht lesbar → leerer Song.
#[cfg(test)]
pub(crate) fn load_song(path: &str) -> song::Song {
    match song::Song::load(path) {
        Ok(song) => {
            eprint!("{path}: {}", song.voice_summary());
            if has_flag("--hands") {
                eprint!("{}", hands::report(&song));
            }
            song
        }
        Err(e) => {
            eprintln!("{path}: {e}");
            song::Song::empty()
        }
    }
}

/// Startzustand. Fenster: Bibliothek aus `store` (den Ort bestimmt nur `main`, siehe
/// [`library_file::Store::default_location`]), dann der Song aus `--song` oder der
/// Startbildschirm (eine Datei per Finder kommt danach über `on_open_files`). Headless
/// (Snapshots, Traces): nie Audio und nie eine Bibliothek (`store` wird ignoriert), ohne
/// `--song` `test.mid`.
pub(crate) fn initial_state(
    menu: Option<AppHandle<State>>,
    store: Option<Box<dyn LibraryStore>>,
    system_lang: Lang,
) -> State {
    let headless = rune::is_headless();
    // Vor dem ersten Text: `State::new` und Adapter lesen `i18n::current`.
    crate::i18n::set_current(system_lang);
    let sync_test = has_flag("--sync-test");
    let mut s = if sync_test {
        let mut s = State::new(song::Song::click_track(600), "Sync-Test".into(), headless);
        s.sync_test = true;
        s
    } else {
        State::start_screen_state(headless)
    };
    s.system_lang = system_lang;
    // Auch im Sync-Test die Bibliothek: Klangquelle (auch ein MIDI-Ausgang) und Latenz-Ausgleich
    // kommen von dort, und der eingestellte Ausgleich wird gemerkt.
    if !headless {
        s.menu = menu;
        // SoundFonts auch dann aus dem Ordner, wenn die Bibliothek nicht beschreibbar ist.
        s.fonts.dir = store.as_ref().map(|st| st.dir().join("soundfonts"));
        let loaded = store.as_ref().map(|st| st.load());
        let (library, notice, writable) = loaded.map_or((Library::default(), None, false), |l| {
            (l.library, l.notice, l.writable)
        });
        let notice = notice.map(|n| (s.texts().errors.library)(&n));
        s.attach_library(library, store.filter(|_| writable), notice);
    }
    if sync_test {
        return s;
    }
    // Windows: Doppelklick im Explorer startet `mypiano.exe PFAD` (`platform::FILE_ARGS`).
    let file = || {
        crate::platform::FILE_ARGS
            .then(|| crate::cli::file_arg(rune::extra_args()).map(str::to_string))
            .flatten()
    };
    let song = arg_value("--song")
        .or_else(file)
        .or_else(|| headless.then(|| DEFAULT_SONG.to_string()));
    if let Some(path) = song {
        s.open_song(Path::new(&path));
    }
    s
}

/// Fenster: Display-Clock-Thread starten und die SoundFont im Hintergrund laden. Headless
/// treibt `poll` die virtuelle Uhr. Den MIDI-Watcher startet erst [`on_ready`].
pub(crate) fn setup(s: &mut State, wake: Waker) {
    let t0 = std::time::Instant::now();
    if let Driver::Threaded {
        display: display @ None,
        ..
    } = &mut s.driver
        && let Some(side) = s.input.side.take()
    {
        let spawned = DisplayClock::spawn(
            s.clock.clone(),
            s.scrub.clone(),
            Shown {
                timeline: s.timeline.clone(),
                targets: s.live.clone(),
            },
            wake.clone(),
            side,
        );
        let _ = s.input.display_thread.set(spawned.thread());
        *display = Some(spawned);
    }
    s.wake = Some(wake.clone());
    let t = std::time::Instant::now();
    s.start_audio_loading(Some(wake));
    let audio_ms = crate::perf::ms_since(t);
    let t = std::time::Instant::now();
    s.update_menu();
    crate::perf::event(
        "setup",
        &[
            ("audio_loading", audio_ms),
            ("menu", crate::perf::ms_since(t)),
            ("total", crate::perf::ms_since(t0)),
        ],
        &[],
    );
}

/// `App::on_ready` (nach dem ersten Bild, im Main-Thread): MIDI-Keyboard-Watcher starten. Er
/// muss in den Main-Thread (siehe `start_watcher`), aber nicht vor das erste Bild: Das Anlegen
/// des CoreMIDI-Clients dauert nach einer Pause 0,5–3 s (docs/performance.md, „Langsame Starts:
/// Ursache gefunden“). Nur im Fenster mit Display-Clock, wie früher in `setup`.
pub(crate) fn on_ready(s: &mut State) {
    if !matches!(
        s.driver,
        Driver::Threaded {
            display: Some(_),
            ..
        }
    ) {
        return;
    }
    let t = std::time::Instant::now();
    s.start_watcher();
    crate::perf::event("midi_watcher", &[("ms", crate::perf::ms_since(t))], &[]);
}

/// Fenster: holt das Ergebnis des SoundFont-Ladens ab (der Waker hat einen Frame erzwungen) und
/// baut dann die View neu (Hinweis weg). Headless (Snapshots, Traces, Tests): virtuelle Zeit
/// `t` auf die Uhr geben; `true` nur, wenn die Wiedergabe am Songende angehalten hat.
pub(crate) fn poll(s: &mut State, t: f64, tx: &mut Tx) -> bool {
    let notice_changed = s.persist(t, tx) | s.expire_font_notice(t, tx) | s.poll_hint(t, tx);
    s.retry_watcher(t, tx);
    let devices_changed = s.poll_devices() | s.poll_interruption() | s.poll_memory();
    if s.poll_audio_loading() {
        return true;
    }
    let Driver::Virtual(clock) = &s.driver else {
        let passes_changed = s.poll_passes();
        return notice_changed || devices_changed || passes_changed;
    };
    clock.set_time(t);
    if let Some(side) = &mut s.input.side {
        side.drain(s.clock.as_ref(), &s.timeline, &s.live);
    }
    let ended = s.scrub.get().is_none()
        && crate::timeline::stop_at_end(clock.as_ref(), s.timeline.duration_s);
    let passes_changed = s.poll_passes();
    s.show_now();
    tx.instant();
    ended || notice_changed || devices_changed || passes_changed
}

/// `App::on_quit` (⌘Q, Dock, letztes Fenster zu, Abmelden): Einstellungen sofort schreiben.
pub(crate) fn on_quit(s: &mut State, _: &mut Tx) {
    s.save_now();
    s.silence_output();
    crate::perf::quit();
}

/// Fensterweite Tastenbelegung. Läuft als `on_key_capture` VOR dem fokussierten Element:
/// Die Leertaste ist immer Play/Pause, auch wenn ein Button den Fokus hat (sonst würde sie den
/// Button drücken), ? öffnet und schließt die Tastenkürzel-Übersicht, Esc schließt, was offen
/// ist. Welche Taste was tut, steht nur in [`SHORTCUTS`]. Ausnahmen: ein Textfeld hat den
/// Fokus (gibt es noch keins) und Tasten-Repeats (gedrückt gehaltene Leertaste soll nicht
/// flackern).
pub(crate) fn on_key_capture(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if tx.text_focused() {
        return false;
    }
    // iPad: Eine Taste heißt, es gibt eine Hardware-Tastatur (Kürzel ab jetzt zeigen; die
    // View läuft nach dem Handler ohnehin neu).
    s.saw_key();
    let plain = !(ev.mods.cmd || ev.mods.ctrl || ev.mods.alt);
    // Sync-Test: ↑/↓ verstellen den Latenz-Ausgleich um 1 ms (Shift: 10 ms), auch gehalten.
    // Hier statt in `on_key`, sonst nähme der fokussierte Tempo-Regler die Pfeile. Nicht in
    // der Übersicht: gilt nur im Sync-Test und steht dort groß im Fenster.
    if s.sync_test && plain {
        let step = if ev.mods.shift { 10.0 } else { 1.0 };
        match ev.key {
            Key::Up => {
                s.nudge_latency(step);
                return true;
            }
            Key::Down => {
                s.nudge_latency(-step);
                return true;
            }
            _ => {}
        }
    }
    if ev.key == Key::Escape && plain && s.escape() {
        return true;
    }
    let shortcut = shortcut_for(ev, true, s.native_menu);
    // Über der Übersicht wirkt nur ? (schließen); alles andere bleibt dahinter liegen.
    if s.shortcuts_open {
        if shortcut.is_some_and(|sc| sc.action == Action::Shortcuts) && !tx.key_repeat() {
            s.toggle_shortcuts();
        }
        return plain;
    }
    let Some(shortcut) = shortcut else {
        return false;
    };
    if shortcut.repeat || !tx.key_repeat() {
        s.run(shortcut.action, tx);
    }
    true
}

/// Tasten, die der fokussierte Regler zuerst bekommt (← / → am Tempo-Regler bleiben dort):
/// A/B Loop-Beginn/-Ende, L Loop an/aus, W Warte-Modus an/aus, ← / → einen Takt zurück/vor
/// (alles aus [`SHORTCUTS`]).
pub(crate) fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if tx.text_focused() {
        return false;
    }
    let Some(shortcut) = shortcut_for(ev, false, s.native_menu) else {
        return false;
    };
    if shortcut.repeat || !tx.key_repeat() {
        s.run(shortcut.action, tx);
    }
    true
}
