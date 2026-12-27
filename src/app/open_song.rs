//! Song öffnen und wechseln, Akkord-Zeitleiste.

use std::time::Instant;

use super::*;
use crate::perf;

/// Akkord-Zeitleiste eines Songs. Mit `--chords` zusätzlich als Liste auf stderr (Takt:Schlag,
/// Sekunde, Name), zum Vergleich mit den Noten.
pub(crate) fn song_chords(song: &song::Song, naming: NoteNaming) -> ChordTimeline {
    let chords = song.chords(naming);
    if has_flag("--chords") {
        eprint!("{}", chord_listing(song, &chords));
    }
    chords
}

/// Lesbare Liste der Akkorde mit Takt und Schlag ihres Beginns, Beginn und Ende in Sekunden
/// (Lücken = keine Anzeige).
pub(crate) fn chord_listing(song: &song::Song, chords: &ChordTimeline) -> String {
    let mut out = format!("Tonart: {}\n", key_listing(&song.keys));
    out.push_str(&format!(
        "{} Akkordwechsel (ungeglättet {})\n",
        chords.spans.len(),
        song.chords_per_beat().spans.len()
    ));
    for span in &chords.spans {
        let i = song.beats.partition_point(|b| b.time_s < span.start - 1e-9);
        let at = song
            .beats
            .get(i)
            .map_or("?".to_string(), |b| format!("{}:{}", b.bar, b.beat));
        out.push_str(&format!(
            "  T{at:<7} {:>7.2}–{:.2} s  {}\n",
            span.start, span.end, span.name
        ));
    }
    out
}

/// „Es-Dur, ab 12.0 s E-Dur (Datei)“ bzw. „B-Dur (geschätzt)“.
fn key_listing(keys: &crate::theory::key::KeyMap) -> String {
    use crate::theory::key::KeySource;
    let changes: Vec<String> = keys
        .changes
        .iter()
        .enumerate()
        .map(|(i, (t, k))| match i {
            0 => k.name(NoteNaming::German),
            _ => format!("ab {t:.1} s {}", k.name(NoteNaming::German)),
        })
        .collect();
    let source = match keys.source {
        KeySource::File => "Datei",
        KeySource::Estimated => "geschätzt",
        KeySource::Unknown => return "unbekannt".into(),
    };
    format!("{} ({source})", changes.join(", "))
}

pub(crate) fn title_of(path: &Path) -> String {
    path.file_stem()
        .map_or_else(|| "Song".into(), |s| s.to_string_lossy().into_owned())
}

impl State {
    /// Öffnet eine MIDI-Datei. Ist sie nicht lesbar, bleibt der alte Song (oder der
    /// Startbildschirm), mit Hinweis. Kennt die Bibliothek den Song (per Hash, sonst per
    /// Pfad), kommen seine Einstellungen zurück; vorher gehen die des alten Songs hinein.
    pub fn open_song(&mut self, path: &Path) {
        // iOS: erst eine Kopie in den App-Ordner (Mac: derselbe Pfad).
        let path = &self.keep_song_copy(path);
        // Zeiten der Schritte für `scripts/perf.sh` (nur mit `MYPIANO_PERF` geschrieben).
        let t0 = Instant::now();
        let bytes = std::fs::read(path).map_err(song::LoadError::Io);
        let read_ms = perf::ms_since(t0);
        let loaded = bytes.and_then(|bytes| {
            let (song, times) = song::Song::from_bytes_timed(&bytes)?;
            let t = Instant::now();
            let key = library_file::song_key(&bytes);
            Ok((song, times, key, perf::ms_since(t)))
        });
        let (song, times, key, hash_ms) = match loaded {
            Ok(loaded) => loaded,
            Err(e) => {
                eprintln!("{}: {e}", path.display());
                let t = &self.texts().songs;
                let why = match &e {
                    song::LoadError::Io(e) => (t.unreadable)(&e.to_string()),
                    song::LoadError::Midi(e) => (t.not_midi)(&e.to_string()),
                };
                self.song_notice = Some((t.not_opened)(&title_of(path), &why));
                return;
            }
        };
        eprint!("{}: {}", path.display(), song.voice_summary());
        if has_flag("--hands") {
            eprint!("{}", hands::report(&song));
        }
        // Der alte Song mit seiner Position (auch mitten in der Wiedergabe).
        let t = Instant::now();
        self.commit(self.clock.position());
        let title = title_of(path);
        let (_, saved) = self
            .library
            .open(&key, path, &title, song.duration_s, unix_now());
        let library_ms = perf::ms_since(t);
        self.song_key = Some(key);
        self.start_screen = false;
        // Erste Schritte (auch auf Wunsch aus dem Menü) enden mit dem ersten Song.
        self.welcome_requested = false;
        self.info = None;
        let notes = song.notes.len() as f64;
        let t = Instant::now();
        let replaced = self.replace_song(song, title, saved.as_ref());
        let replace_ms = perf::ms_since(t);
        self.library_dirty = true;
        let t = Instant::now();
        self.refresh_recent();
        let recent_ms = perf::ms_since(t);
        if perf::on() {
            perf::event(
                "open",
                &[
                    ("read", read_ms),
                    ("parse", times.parse_s * 1000.0),
                    ("build", times.build_s * 1000.0),
                    ("hands", times.hands_s * 1000.0),
                    ("hash", hash_ms),
                    ("chords", replaced.chords_ms),
                    ("view_data", replaced.view_data_ms),
                    ("audio_switch", replaced.audio_switch_ms),
                    ("replace", replace_ms),
                    ("library", library_ms),
                    ("recent", recent_ms),
                    ("total", perf::ms_since(t0)),
                    ("notes", notes),
                ],
                &[("song", &self.song_title)],
            );
        }
    }

    /// Neuer Song: Wiedergabe stoppt. Mit gespeicherten Einstellungen gelten diese, sonst
    /// Position 0 und neuer Vorschlag, das Tempo bleibt. Im Fenster startet ein neuer
    /// Audio-Stream (siehe [`Self::start_audio_loading`]).
    pub(crate) fn replace_song(
        &mut self,
        song: song::Song,
        title: String,
        saved: Option<&SongSettings>,
    ) -> ReplaceTimes {
        self.clock.pause();
        self.clock.seek(0.0);
        let mut song = song;
        song.name_voices(self.lang());
        self.song = Arc::new(song);
        self.song_title = title;
        self.song_notice = None;
        self.mix = mix::suggest_mix(&self.song.voices);
        self.hand_mode = HandMode::Both;
        let t = Instant::now();
        self.chords = Arc::new(song_chords(&self.song, self.note_naming()));
        let chords_ms = perf::ms_since(t);
        self.bars = Arc::new(Bars::of(&self.song));
        self.loop_range = None;
        self.loop_on = false;
        self.loop_preview = None;
        self.scrub.set(None);
        self.clock.set_loop(None);
        self.fonts.song = None;
        self.fonts.song_out = None;
        self.aids = AidsState::new(self.speed_pct);
        if let Some(saved) = saved {
            self.apply_settings(saved);
        }
        let t = Instant::now();
        if let Driver::Threaded { switch, .. } = &self.driver {
            // Stumm weiter, bis der neue Stream läuft: Die alte AudioClock spielte noch den
            // alten Song. Sie (und ihr Stream) fällt sofort, aber nicht im UI-Thread.
            super::sound::drop_clock(switch.switch_to(Arc::new(WallClock::new())));
            self.audio_live = false;
            self.fonts.load_kind = LoadKind::Start;
            // Ohne Waker lief `setup` noch nicht (Datei per Finder beim Start, `on_open_files`
            // vor dem ersten Frame): `setup` startet das Laden gleich selbst, mit Waker und
            // für diesen Song. Sonst lüde die SoundFont zweimal.
            if self.wake.is_some() {
                self.start_audio_loading(self.wake.clone());
            }
        }
        let audio_switch_ms = perf::ms_since(t);
        let t = Instant::now();
        self.rebuild_view_data();
        let view_data_ms = perf::ms_since(t);
        self.clock_changed();
        ReplaceTimes {
            chords_ms,
            view_data_ms,
            audio_switch_ms,
        }
    }
}

/// Dauer der Schritte von [`State::replace_song`] in ms (für `scripts/perf.sh`).
pub(crate) struct ReplaceTimes {
    pub chords_ms: f64,
    pub view_data_ms: f64,
    /// Alte Uhr gegen die Wanduhr tauschen (der alte Stream fällt hier) und Laden starten.
    pub audio_switch_ms: f64,
}
