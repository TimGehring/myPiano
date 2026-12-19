//! Song öffnen und wechseln, Akkord-Zeitleiste.

use super::*;

/// Akkord-Zeitleiste eines Songs. Mit `--chords` zusätzlich als Liste auf stderr (Takt:Schlag,
/// Sekunde, Name), zum Vergleich mit den Noten.
pub(crate) fn song_chords(song: &song::Song) -> ChordTimeline {
    let chords = song.chords();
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
            0 => k.name(),
            _ => format!("ab {t:.1} s {}", k.name()),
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
        let loaded = std::fs::read(path)
            .map_err(song::LoadError::Io)
            .and_then(|bytes| {
                Ok((
                    song::Song::from_bytes(&bytes)?,
                    library_file::song_key(&bytes),
                ))
            });
        let (song, key) = match loaded {
            Ok(loaded) => loaded,
            Err(e) => {
                eprintln!("{}: {e}", path.display());
                self.song_notice = Some(format!("{} nicht geöffnet: {e}", title_of(path)));
                return;
            }
        };
        eprint!("{}: {}", path.display(), song.voice_summary());
        if has_flag("--hands") {
            eprint!("{}", hands::report(&song));
        }
        // Der alte Song mit seiner Position (auch mitten in der Wiedergabe).
        self.commit(self.clock.position());
        let title = title_of(path);
        let (_, saved) = self
            .library
            .open(&key, path, &title, song.duration_s, unix_now());
        self.song_key = Some(key);
        self.start_screen = false;
        // Erste Schritte (auch auf Wunsch aus dem Menü) enden mit dem ersten Song.
        self.welcome_requested = false;
        self.info = None;
        self.replace_song(song, title, saved.as_ref());
        self.library_dirty = true;
        self.refresh_recent();
    }

    /// Neuer Song: Wiedergabe stoppt. Mit gespeicherten Einstellungen gelten diese, sonst
    /// Position 0 und neuer Vorschlag, das Tempo bleibt. Im Fenster startet ein neuer
    /// Audio-Stream (siehe [`Self::start_audio_loading`]).
    pub(crate) fn replace_song(
        &mut self,
        song: song::Song,
        title: String,
        saved: Option<&SongSettings>,
    ) {
        self.clock.pause();
        self.clock.seek(0.0);
        self.song = Arc::new(song);
        self.song_title = title;
        self.song_notice = None;
        self.mix = mix::suggest_mix(&self.song.voices);
        self.hand_mode = HandMode::Both;
        self.chords = Arc::new(song_chords(&self.song));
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
        if let Driver::Threaded { switch, .. } = &self.driver {
            // Stumm weiter, bis der neue Stream läuft: Die alte AudioClock spielte noch den
            // alten Song. Sie (und ihr Stream) fällt hier, im UI-Thread.
            switch.switch_to(Arc::new(WallClock::new()));
            self.audio_live = false;
            self.fonts.load_kind = LoadKind::Start;
            // Ohne Waker lief `setup` noch nicht (Datei per Finder beim Start, `on_open_files`
            // vor dem ersten Frame): `setup` startet das Laden gleich selbst, mit Waker und
            // für diesen Song. Sonst lüde die SoundFont zweimal.
            if self.wake.is_some() {
                self.start_audio_loading(self.wake.clone());
            }
        }
        self.rebuild_view_data();
        self.clock_changed();
    }
}
