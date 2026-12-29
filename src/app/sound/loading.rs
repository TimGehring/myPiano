//! Klangquelle: Ton im Hintergrund starten und die Uhr umschalten.

use super::*;

/// Ergebnis des Hintergrund-Ladens: laufende Audio-Ausgabe oder lesbarer Grund.
pub(crate) type AudioResult = Result<AudioReady, String>;

/// Laufender Ton für `install_audio`: Uhr, geladene SoundFont, fehlende Instrumente.
pub struct AudioReady {
    pub(crate) clock: Arc<dyn Clock>,
    /// Die SoundFont, mit der es klingt (`None`: ein MIDI-Ausgang).
    pub(crate) font: Option<soundfont_synth::LoadedFont>,
    /// Der MIDI-Ausgang, an den es geht (`None`: eine SoundFont).
    pub(crate) output: Option<String>,
    pub(crate) missing: Vec<String>,
    pub(crate) description: String,
    /// Die echte Audio-Uhr (für `--sync-test`), in Tests keine.
    pub(crate) sync: Option<Arc<engine::AudioClock>>,
    /// Lautstärke-Ausgleich der SoundFont (gemessen oder aus der Bibliothek), für die
    /// Bibliothek; `None` bei einem MIDI-Ausgang oder wenn die Messung scheiterte.
    pub(crate) level: Option<FontLevel>,
}

/// Startet den Ton für einen Song mit einer geladenen SoundFont und ihrem Ausgleich (Gain,
/// linear, gilt sofort). Im Fenster [`start_audio_output`], in Tests eine Fake-Uhr (nie ein
/// echtes Audiogerät).
pub(crate) type AudioStarter = fn(&song::Song, soundfont_synth::LoadedFont, f32) -> AudioResult;

/// Misst die Lautheit des Referenzstücks mit einer SoundFont (LUFS). Im Fenster
/// [`font_level::measure`], in Tests ein fester Wert (die echte Messung dauert im Debug-Build
/// Sekunden).
pub(crate) type FontMeter = fn(&soundfont_synth::LoadedFont) -> Result<f64, String>;

pub(crate) fn start_audio_output(
    song: &song::Song,
    font: soundfont_synth::LoadedFont,
    gain: f32,
) -> AudioResult {
    let out = cpal_output::start(song, font, gain)?;
    Ok(AudioReady {
        clock: out.clock.clone(),
        font: Some(out.font),
        output: None,
        missing: out.missing,
        description: out.description,
        sync: Some(out.clock),
        level: None,
    })
}

/// Was der Hintergrund-Job braucht: Starter, MIDI-Starter, Messer.
pub(crate) type Loaders = (AudioStarter, MidiStarter, FontMeter);

/// SoundFont aus einer Datei: Kennt die Bibliothek Name, Größe und Zeit, gilt deren Hash
/// (kein Hashen); sonst wird beim Lesen gehasht.
fn load_font(path: &Path, levels: &[FontLevel]) -> Result<soundfont_synth::LoadedFont, String> {
    let known = font_level::stamp(path)
        .and_then(|stamp| library::font_by_stamp(levels, &stamp))
        .map(|l| l.sha256.clone());
    match known {
        Some(sha) => {
            let mut font = soundfont_synth::load_soundfont(path)?;
            font.sha256 = Some(sha);
            Ok(font)
        }
        None => soundfont_synth::load_soundfont_hashed(path),
    }
}

/// Ausgleich der SoundFont: aus der Bibliothek (per Hash, Stempel nachgeführt), sonst gemessen
/// (eine alte Messung behält ihre Nachjustierung). Scheitert die Messung: keiner.
fn resolve_level(
    font: &soundfont_synth::LoadedFont,
    levels: &[FontLevel],
    meter: FontMeter,
) -> Option<FontLevel> {
    let sha256 = font.sha256.clone()?;
    let stamp = font_level::stamp(&font.path).unwrap_or_else(|| library::FontStamp {
        file: font.name.clone(),
        size: 0,
        modified: 0,
    });
    let known = library::font_by_hash(levels, &sha256);
    if let Some(level) = known.filter(|l| l.method == font_level::METHOD) {
        return Some(FontLevel {
            stamp,
            ..level.clone()
        });
    }
    let t0 = std::time::Instant::now();
    match meter(font) {
        Ok(lufs) => {
            let level = FontLevel {
                sha256,
                stamp,
                lufs,
                trim_db: known.map_or(0.0, |l| l.trim_db),
                method: font_level::METHOD,
            };
            eprintln!(
                "SoundFont {}: {lufs:.1} LUFS, Ausgleich {:+.1} dB ({} ms gemessen)",
                font.name,
                level.gain_db(font_level::REFERENCE_LUFS),
                t0.elapsed().as_millis()
            );
            if crate::perf::on() {
                crate::perf::event(
                    "font_measure",
                    &[("ms", crate::perf::ms_since(t0)), ("lufs", lufs)],
                    &[("font", &font.name)],
                );
            }
            Some(level)
        }
        Err(e) => {
            eprintln!("SoundFont {}: Lautheit nicht gemessen ({e})", font.name);
            None
        }
    }
}

/// Startet den Ton für einen Song an einem MIDI-Ausgang (Portname). Im Fenster
/// [`start_midi_output`], in Tests eine Fake-Uhr (nie ein echtes Gerät).
pub(crate) type MidiStarter = fn(&song::Song, &str) -> AudioResult;

pub(crate) fn start_midi_output(song: &song::Song, port: &str) -> AudioResult {
    let out = cpal_output::start_midi(song, port, midir_out::open_port)?;
    Ok(AudioReady {
        clock: out.clock.clone(),
        font: None,
        output: Some(port.to_owned()),
        missing: Vec::new(),
        description: out.description,
        sync: Some(out.clock),
        level: None,
    })
}

/// Läuft im Hintergrund: SoundFont laden (oder wiederverwenden, oder hinzufügen), beim ersten
/// Mal ihre Lautheit messen, Stream mit ihrem Ausgleich starten. `levels` ist eine Kopie der
/// gemessenen SoundFonts aus der Bibliothek. Jeder Fehler wird ein lesbarer Grund, nie ein
/// Panic.
pub(crate) fn load_audio(
    song: &song::Song,
    source: FontSource,
    levels: &[FontLevel],
    (starter, midi_starter, meter): Loaders,
) -> AudioResult {
    let t0 = std::time::Instant::now();
    let reused = matches!(source, FontSource::Reuse(_));
    let font = match source {
        FontSource::Midi(port) => return midi_starter(song, &port),
        FontSource::Reuse(font) => font,
        FontSource::Path(path) => load_font(&path, levels)?,
        FontSource::Import { src, dir } => {
            let mut font = soundfont_synth::load_soundfont_hashed(&src)?;
            let dest = soundfont_dir::import(&src, &dir)?;
            font.name = dest
                .file_name()
                .map_or_else(|| font.name.clone(), |n| n.to_string_lossy().into_owned());
            font.path = dest;
            font
        }
        FontSource::Missing(reason) => return Err(reason),
    };
    let load_ms = crate::perf::ms_since(t0);
    let level = resolve_level(&font, levels, meter);
    let gain = level
        .as_ref()
        .map_or(1.0, |l| l.gain(font_level::REFERENCE_LUFS));
    let start = |font| {
        starter(song, font, gain).map(|mut ready| {
            ready.level = level.clone();
            ready
        })
    };
    if !crate::perf::on() {
        return start(font);
    }
    // Messung (`scripts/perf.sh`): SoundFont lesen, dann Synth + Stream starten.
    let name = font.name.clone();
    let t1 = std::time::Instant::now();
    let result = start(font);
    crate::perf::event(
        "font_load",
        &[
            ("load", load_ms),
            ("start", crate::perf::ms_since(t1)),
            ("reused", f64::from(u8::from(reused))),
        ],
        &[("font", &name)],
    );
    result
}

/// Eine abgelöste Uhr: kurz ausklingen lassen (Release der losgelassenen Noten), dann fällt sie
/// und mit ihr ihr Stream. Eigener Thread, damit der UI-Thread nicht wartet.
pub(crate) fn retire_clock(old: Arc<dyn Clock>) {
    drop_clock_after(old, Duration::from_millis(300));
}

/// Eine abgelöste Uhr ohne Ausklang beenden (neuer Song: der alte soll sofort verstummen),
/// aber nicht im UI-Thread: Der Abbau des cpal-Streams dauert ~40–50 ms (Schritt 17).
pub(crate) fn drop_clock(old: Arc<dyn Clock>) {
    drop_clock_after(old, Duration::ZERO);
}

fn drop_clock_after(old: Arc<dyn Clock>, delay: Duration) {
    let spawned = std::thread::Builder::new()
        .name("retire-clock".into())
        .spawn(move || {
            std::thread::sleep(delay);
            drop(old);
        });
    if let Err(e) = spawned {
        // Die Closure ist mit dem Fehler schon gefallen und mit ihr die Uhr.
        eprintln!("Audio: alte Uhr sofort beendet ({e})");
    }
}

/// `--sync-test`: druckt jede Sekunde Puffergröße und Latenz, damit sie sich neben dem Hören
/// (Klick vs. Aufleuchten der Taste) ablesen lassen.
pub(crate) fn spawn_sync_report(clock: &Arc<engine::AudioClock>) {
    // Schwach: Die Uhr (und mit ihr Stream und MIDI-Sende-Thread) soll beim Quellenwechsel
    // fallen können, der Bericht endet dann.
    let weak = Arc::downgrade(clock);
    let spawned = std::thread::Builder::new()
        .name("sync-report".into())
        .spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let Some(clock) = weak.upgrade() else {
                    return;
                };
                let p = clock.stats();
                if p.callbacks == 0 {
                    eprintln!("Sync-Test: Stream liefert noch keine Callbacks");
                    continue;
                }
                eprintln!(
                    "Sync-Test: Puffer {} Frames, Latenz (playback − callback) {:.1} ms, \
                     Latenz-Ausgleich {:.0} ms, Position {:.3} s, {} Callbacks",
                    p.buffer_frames,
                    p.latency_s * 1000.0,
                    clock.display_delay() * 1000.0,
                    clock.position(),
                    p.callbacks,
                );
            }
        });
    if let Err(e) = spawned {
        eprintln!("Sync-Test: Bericht-Thread nicht gestartet: {e}");
    }
}

impl State {
    /// Startet im Hintergrund: SoundFont laden (falls noch nicht geschehen) und einen Stream für
    /// den aktuellen Song öffnen. Nur im Fenster. Ein laufendes Laden für einen vorigen Song
    /// wird verworfen (sein `Reply` fällt). `wake` erzwingt einen Frame, wenn es fertig ist;
    /// dann holt `poll` das Ergebnis ab.
    pub(crate) fn start_audio_loading(&mut self, wake: Option<Waker>) {
        if !matches!(self.driver, Driver::Threaded { .. }) {
            return;
        }
        let song = self.song.clone();
        let source = self.font_source();
        if self.font.is_none() {
            self.audio_notice = Some(self.texts().sound.loading.to_string());
        }
        self.fonts.loading = match &source {
            FontSource::Reuse(_) | FontSource::Missing(_) => None,
            FontSource::Midi(port) => Some(port.clone()),
            FontSource::Path(p) | FontSource::Import { src: p, .. } => {
                p.file_name().map(|n| n.to_string_lossy().into_owned())
            }
        };
        let loaders = (self.starter, self.midi_starter, self.font_meter);
        let levels = self.library.fonts.clone();
        match rune::task::spawn_reply("audio", wake, move || {
            load_audio(&song, source, &levels, loaders)
        }) {
            Ok(reply) => self.audio_load = Some(reply),
            Err(e) => {
                let reason = (self.texts().sound.load_not_started)(&e.to_string());
                self.install_audio(Err(reason))
            }
        }
    }

    /// Welche SoundFont der nächste Stream bekommt: eine hinzuzufügende, sonst `--soundfont`,
    /// sonst die gewählte (bzw. erste) im Ordner. Ist sie schon geladen, wird sie
    /// wiederverwendet.
    pub(crate) fn font_source(&mut self) -> FontSource {
        if let Some(src) = self.fonts.import.take() {
            return match self.fonts.dir.clone() {
                Some(dir) => FontSource::Import { src, dir },
                None => FontSource::Missing(self.texts().sound.no_font_dir.into()),
            };
        }
        if let Some(port) = self.fonts.wanted_output() {
            return FontSource::Midi(port.to_owned());
        }
        let path = self
            .fonts
            .cli
            .clone()
            .or_else(|| self.fonts.wanted_file().map(|f| f.path.clone()));
        match path {
            Some(path) => match &self.font {
                Some(font) if font.path == path => FontSource::Reuse(font.clone()),
                _ => FontSource::Path(path),
            },
            None => FontSource::Missing(match &self.fonts.dir {
                Some(dir) => (self.texts().sound.no_font_in)(&dir.display().to_string()),
                None => self.texts().sound.no_font_dir.into(),
            }),
        }
    }

    /// Holt ein fertiges Hintergrund-Ergebnis ab. `true`, wenn sich etwas geändert hat.
    pub(crate) fn poll_audio_loading(&mut self) -> bool {
        let Some(result) = self.audio_load.as_mut().and_then(|r| r.take()) else {
            return false;
        };
        self.audio_load = None;
        let aborted = self.texts().sound.load_aborted;
        let result = result.unwrap_or_else(|e| Err(aborted(&format!("{e:?}"))));
        self.install_audio(result);
        true
    }

    pub(crate) fn install_audio(&mut self, result: AudioResult) {
        let kind = self.fonts.load_kind;
        self.fonts.load_kind = LoadKind::Start;
        let loading = self.fonts.loading.take();
        match result {
            Ok(output) if output.output.is_some() => {
                let port = output.output.clone().unwrap_or_default();
                eprintln!("Audio: {}", output.description);
                if self.sync_test
                    && let Some(clock) = &output.sync
                {
                    spawn_sync_report(clock);
                }
                self.fonts.set_notice(None);
                self.input.slot.exclude(Some(port.clone()));
                let delay = self.fonts.latency(&port) / 1000.0;
                self.output = Some(port);
                self.install_clock(Ok(output.clock));
                self.clock.set_display_delay(delay);
                self.clock_changed();
            }
            // MIDI-Ausgang nicht zu öffnen: zurück auf die SoundFont (spielt sie noch, bleibt
            // sie, sonst wird sie geladen).
            Err(reason)
                if loading.is_some()
                    && loading.as_deref() == self.fonts.wanted_output()
                    && kind != LoadKind::Import =>
            {
                eprintln!("MIDI-Ausgang: {reason}");
                self.fonts.drop_output();
                self.output_notice = Some((self.texts().sound.output_fallback)(&reason));
                if !self.audio_live || self.output.is_some() {
                    self.fonts.load_kind = LoadKind::Start;
                    self.reload_font_if_needed();
                }
            }
            Ok(output) => {
                let Some(font) = output.font else {
                    return;
                };
                eprintln!("Audio: {}", output.description);
                if !output.missing.is_empty() {
                    eprintln!(
                        "SoundFont {}: es fehlen {} (Ersatz: das Preset mit der kleinsten Nummer, \
                         in GM-SoundFonts Programm 0)",
                        font.name,
                        output.missing.join(", ")
                    );
                }
                if self.sync_test
                    && let Some(clock) = &output.sync
                {
                    spawn_sync_report(clock);
                }
                if kind == LoadKind::Import {
                    self.fonts.refresh();
                    self.fonts.choose(font.name.clone());
                }
                self.fonts.set_notice(
                    (!output.missing.is_empty())
                        .then(|| (self.texts().sound.instruments_missing)(output.missing.len())),
                );
                if let Some(level) = output.level
                    && self.library.record_font(level)
                {
                    self.library_dirty = true;
                }
                self.font = Some(font);
                self.output = None;
                self.input.slot.exclude(None);
                self.install_clock(Ok(output.clock));
            }
            // Wechsel oder Hinzufügen gescheitert, während die alte SoundFont spielt: Sie
            // spielt weiter, die Wahl geht auf sie zurück.
            Err(reason) if kind != LoadKind::Start && self.audio_live => {
                eprintln!("SoundFont: {reason}");
                if kind == LoadKind::Switch
                    && let Some(font) = &self.font
                {
                    let name = font.name.clone();
                    self.fonts.choose(name);
                }
                let notice = (self.texts().sound.font_not_loaded)(&reason);
                self.fonts.set_notice(Some(notice));
            }
            Err(reason) => self.install_clock(Err(reason)),
        }
    }

    /// Ton da: auf die Audio-Uhr umschalten (an der aktuellen Position, Play/Pause und Tempo
    /// bleiben), die Gains der Stimmen ≠ 100 % vorher an die neue Uhr. Kein Ton: stumm weiter mit
    /// der Wanduhr, Grund als Hinweis.
    pub(crate) fn install_clock(&mut self, clock: Result<Arc<dyn Clock>, String>) {
        match clock {
            Ok(clock) => {
                // Gains zuerst an die neue Uhr: `switch_to` schlägt gehaltene Töne dort neu an,
                // und eine stumme Stimme soll dabei nicht kurz aufklingen.
                for (voice, m) in self.mix.iter().enumerate() {
                    if m.gain() != 1.0 {
                        clock.set_voice_gain(voice, m.gain());
                    }
                }
                if let Driver::Threaded { switch, .. } = &self.driver {
                    // Die alte Uhr hält an (Noten los), klingt aber noch aus, bevor ihr Stream
                    // endet: nicht sofort fallen lassen. Die neue schlägt an derselben Stelle an,
                    // was gerade gehalten wird.
                    retire_clock(switch.switch_to(clock));
                }
                if crate::perf::on() {
                    let font = self.font.as_ref().map_or("", |f| f.name.as_str());
                    crate::perf::event("audio_ready", &[], &[("font", font)]);
                }
                self.audio_live = true;
                self.audio_notice = None;
            }
            Err(reason) => {
                eprintln!("Audio aus: {reason}");
                self.audio_notice = Some((self.texts().sound.no_sound)(&reason));
            }
        }
        self.clock_changed();
    }
}
