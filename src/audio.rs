//! Audio-Ausgabe: cpal-Stream + rustysynth. Der Ton ist die Master-Clock.
//!
//! ```text
//! UI-Thread ──(seq, Command)──▶ rtrb ──▶ Audio-Callback: Engine
//!                                         Transport (Sequencer) → RustySynth → Samples
//! Display-Clock ◀── triple_buffer ◀────── Published { anchor, applied, … }
//! ```
//!
//! - [`Engine`] ist der Inhalt des Callbacks, ohne cpal: testbar mit einem Fake-Synth.
//! - [`AudioClock`] ist der [`Clock`] für UI und Display-Clock. Er schickt Befehle und liest
//!   den zuletzt veröffentlichten Anker.
//!
//! **Zeitbasis:** Anker-Zeiten (`ClockAnchor::at`) sind Sekunden auf der Uhr des Streams
//! (`StreamInstant`, auf macOS `mach_absolute_time`). Der Callback bekommt dafür den Zeitpunkt,
//! an dem sein erstes Sample tatsächlich aus dem Gerät kommt (`timestamp().playback`, enthält
//! Puffer, Geräte-Latenz und Safety-Offset). Die Display-Clock liest „jetzt“ über
//! `Stream::now()` auf derselben Uhr. So ist die Ausgabelatenz eingerechnet, ohne zwei Uhren
//! ineinander umzurechnen.
//!
//! **Echtzeit:** Im Callback keine Allokation, kein Lock, keine Ausgabe. Puffer werden in
//! [`Engine::new`] angelegt, Befehle kommen über `rtrb`, der Anker geht über `triple_buffer`.

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rtrb::{Consumer, Producer, RingBuffer};
use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};

use crate::playback::{
    Clock, ClockAnchor, Command, LoopSpan, MidiEvent, Sequencer, Synth, Transport,
};
use crate::song::{ControlKind, Song};

/// Platz für Befehle, die der Audio-Thread noch nicht abgeholt hat. Er holt bei jedem Puffer
/// (alle paar ms) alle ab; 256 reichen auch für schnelles Ziehen am Tempo-Regler.
const COMMAND_CAPACITY: usize = 256;
/// Frames pro Render-Durchgang. Größere cpal-Puffer werden in mehreren Durchgängen gefüllt.
const MAX_FRAMES: usize = 4096;

/// Was der Audio-Thread nach jedem Puffer veröffentlicht.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Published {
    /// Song-Position des ersten Samples dieses Puffers, `at` = wann es zu hören ist. `pos` ist
    /// **linear** (ohne Loop-Umbruch gezählt), `looping` der aktive Loop zum Falten.
    pub anchor: ClockAnchor,
    /// Laufende Nummer des letzten verarbeiteten Befehls.
    pub applied: u64,
    pub buffer_frames: u32,
    /// `playback − callback`: Puffer + Geräte-Latenz.
    pub latency_s: f64,
    /// Anzahl der Callbacks bisher (0 = Stream läuft noch nicht).
    pub callbacks: u64,
    /// Lineare Position des letzten Play/Seek. Davor hat der Ton nicht begonnen, also geht auch
    /// die extrapolierte Position nie darunter (siehe [`Published::position`]).
    pub floor: f64,
}

impl Published {
    /// Song-Position zur Stream-Zeit `now`.
    ///
    /// Bewusst **ohne** Klemme auf `now ≥ at` (anders als [`ClockAnchor::position`]): `at` liegt
    /// um die Ausgabelatenz in der Zukunft, und die ist meist länger als ein Puffer (gemessen
    /// 14 ms gegenüber 11,6 ms). Mit Klemme stünde die Position bis zum nächsten Puffer still,
    /// die Roll ruckelte im Puffertakt. `now < at` heißt einfach: gerade ist ein früheres
    /// Sample zu hören. Nur direkt nach Play/Seek gibt es kein früheres, daher `floor`.
    ///
    /// Gefaltet wird erst danach: Linear ist die Extrapolation über einen Loop-Umbruch hinweg
    /// stetig, vorwärts (über B hinaus → ab A) wie rückwärts (kurz nach dem Umbruch ist noch
    /// das Ende vor B zu hören).
    pub fn position(&self, now: f64) -> f64 {
        let a = &self.anchor;
        let linear = if a.playing {
            (a.pos + (now - a.at) * a.speed).max(self.floor)
        } else {
            a.pos
        };
        a.fold(linear)
    }
}

impl Default for Published {
    fn default() -> Self {
        Published {
            anchor: ClockAnchor::START,
            applied: 0,
            buffer_frames: 0,
            latency_s: 0.0,
            callbacks: 0,
            floor: 0.0,
        }
    }
}

// ───────────────────────────── Engine (Audio-Thread) ─────────────────────────────

/// Alles, was im Audio-Callback läuft.
pub struct Engine<S> {
    transport: Transport,
    synth: S,
    commands: Consumer<(u64, Command)>,
    publish: triple_buffer::Input<Published>,
    left: Vec<f32>,
    right: Vec<f32>,
    sample_rate: f64,
    channels: usize,
    applied: u64,
    callbacks: u64,
}

impl<S: Synth> Engine<S> {
    pub fn new(
        transport: Transport,
        synth: S,
        commands: Consumer<(u64, Command)>,
        publish: triple_buffer::Input<Published>,
        sample_rate: u32,
        channels: usize,
    ) -> Engine<S> {
        Engine {
            transport,
            synth,
            commands,
            publish,
            left: vec![0.0; MAX_FRAMES],
            right: vec![0.0; MAX_FRAMES],
            sample_rate: f64::from(sample_rate),
            channels: channels.max(1),
            applied: 0,
            callbacks: 0,
        }
    }

    /// Ein cpal-Callback: Befehle anwenden, `data` (interleaved) füllen, Anker veröffentlichen.
    /// `playback_s`: Stream-Zeit, zu der das erste Frame von `data` zu hören ist.
    pub fn process(&mut self, data: &mut [f32], playback_s: f64, latency_s: f64) {
        while let Ok((seq, command)) = self.commands.pop() {
            self.transport.apply(command, &mut self.synth);
            self.applied = seq;
        }
        let anchor = ClockAnchor {
            pos: self.transport.linear(),
            at: playback_s,
            speed: self.transport.speed(),
            playing: self.transport.is_playing(),
            looping: self.transport.engaged_loop(),
        };
        let floor = self.transport.floor();
        let frames = data.len() / self.channels;
        for chunk in data.chunks_mut(MAX_FRAMES * self.channels) {
            let n = chunk.len() / self.channels;
            let (left, right) = (&mut self.left[..n], &mut self.right[..n]);
            self.transport
                .render(self.sample_rate, &mut self.synth, left, right);
            for (i, frame) in chunk.chunks_exact_mut(self.channels).enumerate() {
                match frame {
                    [mono] => *mono = 0.5 * (left[i] + right[i]),
                    [l, r, rest @ ..] => {
                        *l = left[i];
                        *r = right[i];
                        rest.fill(0.0);
                    }
                    [] => {}
                }
            }
        }
        self.callbacks += 1;
        self.publish.write(Published {
            anchor,
            applied: self.applied,
            buffer_frames: frames as u32,
            latency_s,
            callbacks: self.callbacks,
            floor,
        });
    }
}

/// rustysynth als [`Synth`].
pub struct RustySynth(pub Synthesizer);

impl Synth for RustySynth {
    fn midi(&mut self, event: MidiEvent) {
        let s = &mut self.0;
        match event {
            MidiEvent::NoteOn {
                channel,
                key,
                velocity,
            } => s.note_on(channel.into(), key.into(), velocity.into()),
            MidiEvent::NoteOff { channel, key } => s.note_off(channel.into(), key.into()),
            MidiEvent::Control { channel, kind } => {
                let (command, d1, d2) = match kind {
                    ControlKind::Program(p) => (0xC0, i32::from(p), 0),
                    ControlKind::Controller { controller, value } => {
                        (0xB0, i32::from(controller), i32::from(value))
                    }
                    ControlKind::PitchBend(v) => (0xE0, i32::from(v & 0x7f), i32::from(v >> 7)),
                };
                s.process_midi_message(channel.into(), command, d1, d2);
            }
            MidiEvent::Reset => s.reset(),
        }
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.0.render(left, right);
    }
}

// ───────────────────────────── AudioClock (UI-Seite) ─────────────────────────────

struct ClockSide {
    commands: Producer<(u64, Command)>,
    published: triple_buffer::Output<Published>,
    /// Nummer des zuletzt gesendeten Befehls.
    sent: u64,
    /// Vorhersage für Befehle, die der Audio-Thread noch nicht verarbeitet hat. Ohne sie zeigte
    /// z. B. der Play-Button direkt nach dem Klick noch den alten Zustand (der Audio-Thread
    /// antwortet erst mit dem nächsten Puffer).
    predicted: ClockAnchor,
    /// Eingestellter Loop (für die Vorhersage: greift er nach einem Befehl?).
    loop_span: Option<LoopSpan>,
}

impl ClockSide {
    /// Der bestätigte Stand des Audio-Threads, oder `None`, solange Befehle unterwegs sind.
    fn confirmed(&mut self) -> Option<Published> {
        let p = *self.published.read();
        (p.applied >= self.sent).then_some(p)
    }

    fn anchor(&mut self) -> ClockAnchor {
        if let Some(p) = self.confirmed() {
            self.predicted = p.anchor;
        }
        self.predicted
    }

    fn position(&mut self, now: f64) -> f64 {
        match self.confirmed() {
            Some(p) => p.position(now),
            None => self.predicted.position(now),
        }
    }
}

/// [`Clock`] mit dem Audio-Thread als Quelle: Befehle gehen über `rtrb` an den
/// [`Engine`], die Position kommt aus dem zuletzt veröffentlichten Anker.
pub struct AudioClock {
    /// Jetzt, in Sekunden auf der Uhr des Streams. Hält auch den Stream am Leben.
    now: Box<dyn Fn() -> f64 + Send + Sync>,
    side: Mutex<ClockSide>,
}

impl AudioClock {
    pub fn new(
        commands: Producer<(u64, Command)>,
        published: triple_buffer::Output<Published>,
        now: Box<dyn Fn() -> f64 + Send + Sync>,
    ) -> AudioClock {
        AudioClock {
            now,
            side: Mutex::new(ClockSide {
                commands,
                published,
                sent: 0,
                predicted: ClockAnchor::START,
                loop_span: None,
            }),
        }
    }

    fn side(&self) -> std::sync::MutexGuard<'_, ClockSide> {
        self.side.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn anchor(&self) -> ClockAnchor {
        self.side().anchor()
    }

    /// Schickt einen Befehl. `make` bekommt den Anker an der **gerade sichtbaren** Position
    /// (Zeit `now`, schon gefaltet) und liefert Befehl und vorhergesagten Anker; so springt
    /// nichts. Ob der Loop danach greift, entscheidet [`ClockAnchor::engage`].
    fn send(&self, make: impl FnOnce(&ClockAnchor, f64) -> (Command, ClockAnchor)) {
        let now = (self.now)();
        let mut side = self.side();
        let base = ClockAnchor {
            pos: side.position(now),
            at: now,
            ..side.anchor()
        };
        let (command, predicted) = make(&base, now);
        let seq = side.sent + 1;
        match side.commands.push((seq, command)) {
            Ok(()) => {
                if let Command::SetLoop { span, .. } = command {
                    side.loop_span = span;
                }
                side.sent += 1;
                side.predicted = predicted.engage(side.loop_span);
            }
            // Nur möglich, wenn der Audio-Thread steht (Gerät weg). Dann bleibt alles stehen.
            Err(_) => {
                eprintln!("Audio: Befehl {command:?} verworfen, Audio-Thread antwortet nicht")
            }
        }
    }

    /// Zuletzt veröffentlichte Werte (Puffergröße, Latenz) für Diagnose und `--sync-test`.
    pub fn stats(&self) -> Published {
        *self.side().published.read()
    }
}

impl Clock for AudioClock {
    fn position(&self) -> f64 {
        let now = (self.now)();
        self.side().position(now)
    }
    fn is_playing(&self) -> bool {
        self.anchor().playing
    }
    fn speed(&self) -> f64 {
        self.anchor().speed
    }
    fn play(&self) {
        self.send(|a, now| (Command::Play, a.play(now)));
    }
    /// Friert an der sichtbaren Position ein und gibt sie dem Audio-Thread mit.
    fn pause(&self) {
        self.send(|a, now| (Command::Pause(a.pos), a.pause(now)));
    }
    fn seek(&self, pos_s: f64) {
        self.send(|a, now| (Command::Seek(pos_s), a.seek(now, pos_s)));
    }
    fn set_speed(&self, speed: f64) {
        self.send(|a, now| (Command::SetSpeed(speed), a.set_speed(now, speed)));
    }
    fn set_loop(&self, span: Option<LoopSpan>) {
        self.send(|a, now| {
            let shown = a.pos;
            (Command::SetLoop { span, shown }, a.rebase(now))
        });
    }
    fn loop_span(&self) -> Option<LoopSpan> {
        self.side().loop_span
    }
    fn is_looping(&self) -> bool {
        self.anchor().looping.is_some()
    }
    /// Ändert den Anker nicht und zählt deshalb nicht als offener Befehl: Er geht mit der
    /// Nummer des letzten Befehls hinaus, die Bestätigung (`applied ≥ sent`) bleibt gültig, und
    /// die Position läuft ohne Umweg über die Vorhersage weiter.
    fn set_voice_gain(&self, voice: usize, gain: f32) {
        let mut side = self.side();
        let seq = side.sent;
        let command = Command::SetVoiceGain { voice, gain };
        if side.commands.push((seq, command)).is_err() {
            eprintln!("Audio: Befehl {command:?} verworfen, Audio-Thread antwortet nicht");
        }
    }
}

// ───────────────────────────── SoundFont & Start ─────────────────────────────

/// Wo SoundFonts gesucht werden, wenn `--soundfont` fehlt.
pub fn soundfont_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(Path::new(&home).join("Library/Application Support/myPiano/soundfonts"))
}

/// `--soundfont PFAD`, sonst die alphabetisch erste `*.sf2` in [`soundfont_dir`].
/// SF3 (Ogg-komprimiert) kann rustysynth nicht lesen.
pub fn find_soundfont(cli: Option<&Path>, dir: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(path) = cli {
        return if path.is_file() {
            Ok(path.to_path_buf())
        } else {
            Err(format!("SoundFont {} nicht gefunden", path.display()))
        };
    }
    let dir = dir.ok_or("kein Home-Verzeichnis")?;
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|_| format!("keine SoundFont in {}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("sf2"))
        })
        .collect();
    found.sort();
    found
        .into_iter()
        .next()
        .ok_or_else(|| format!("keine SoundFont (*.sf2) in {}", dir.display()))
}

fn stream_seconds(t: cpal::StreamInstant) -> f64 {
    t.as_nanos() as f64 / 1e9
}

/// Eine geladene SoundFont mit Dateinamen (für die Beschreibung). Wird für jeden Song
/// wiederverwendet, siehe [`start`].
#[derive(Clone)]
pub struct LoadedFont {
    pub font: Arc<SoundFont>,
    pub name: String,
}

/// Laufende Audio-Ausgabe.
pub struct AudioOutput {
    pub clock: Arc<AudioClock>,
    pub description: String,
    pub font: LoadedFont,
}

/// Liest eine SF2-Datei. Fehler als lesbarer Text.
pub fn load_soundfont(path: &Path) -> Result<LoadedFont, String> {
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let file = File::open(path).map_err(|e| format!("{name}: {e}"))?;
    let font = SoundFont::new(&mut BufReader::new(file))
        .map_err(|e| format!("{name}: keine lesbare SF2-Datei ({e:?})"))?;
    Ok(LoadedFont {
        font: Arc::new(font),
        name,
    })
}

/// Öffnet das Standard-Ausgabegerät und startet einen Stream für `song` (Ton läuft, Wiedergabe
/// pausiert). Für einen neuen Song gibt es einen neuen Stream mit derselben SoundFont. Der alte
/// Stream endet, wenn seine `AudioClock` fällt, und das passiert nie im Callback. Jeder Fehler
/// kommt als lesbarer Text zurück, nie als Panic.
pub fn start(song: &Song, font: LoadedFont) -> Result<AudioOutput, String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or("kein Audio-Ausgabegerät")?;
    let supported = device
        .default_output_config()
        .map_err(|e| format!("Audiogerät: {e}"))?;
    if supported.sample_format() != cpal::SampleFormat::F32 {
        return Err(format!(
            "Audiogerät: Sample-Format {} nicht unterstützt",
            supported.sample_format()
        ));
    }
    let config: cpal::StreamConfig = supported.into();
    let sample_rate = config.sample_rate;
    let channels = usize::from(config.channels);

    let settings = SynthesizerSettings::new(sample_rate as i32);
    let synth =
        Synthesizer::new(&font.font, &settings).map_err(|e| format!("Synthesizer: {e:?}"))?;

    let (producer, consumer) = RingBuffer::new(COMMAND_CAPACITY);
    let (input, output) = triple_buffer::TripleBuffer::new(&Published::default()).split();
    let mut engine = Engine::new(
        Transport::new(Sequencer::new(song)),
        RustySynth(synth),
        consumer,
        input,
        sample_rate,
        channels,
    );

    let stream = device
        .build_output_stream(
            config,
            move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
                let ts = info.timestamp();
                let latency = ts.playback.duration_since(ts.callback).as_secs_f64();
                engine.process(data, stream_seconds(ts.playback), latency);
            },
            |err| eprintln!("Audio: {err}"),
            None,
        )
        .map_err(|e| format!("Audio-Stream: {e}"))?;
    stream.play().map_err(|e| format!("Audio-Stream: {e}"))?;

    let device_name = device
        .description()
        .map(|d| d.name().to_owned())
        .unwrap_or_else(|_| "?".into());
    let description = format!(
        "{device_name}, {sample_rate} Hz, {channels} Kanäle, {}",
        font.name
    );
    let stream = Mutex::new(stream);
    let now = Box::new(move || {
        let stream = stream.lock().unwrap_or_else(|e| e.into_inner());
        stream_seconds(stream.now())
    });
    Ok(AudioOutput {
        clock: Arc::new(AudioClock::new(producer, output, now)),
        description,
        font,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::song::{Note, SongInfo, Voice};
    use std::sync::atomic::{AtomicU64, Ordering};

    #[derive(Default)]
    struct FakeSynth {
        events: Vec<MidiEvent>,
    }

    impl Synth for FakeSynth {
        fn midi(&mut self, event: MidiEvent) {
            self.events.push(event);
        }
        fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
            left.fill(0.25);
            right.fill(-0.25);
        }
    }

    const SR: u32 = 48_000;

    fn song() -> Song {
        let notes = vec![Note {
            midi: 60,
            start_s: 0.0,
            duration_s: 2.0,
            velocity: 100,
            voice: 0,
            channel: 0,
        }];
        Song {
            info: SongInfo::default(),
            voices: vec![Voice::for_test(0, 0, 1)],
            duration_s: 2.0,
            notes,
            controls: Vec::new(),
            beats: Vec::new(),
        }
    }

    /// Engine + AudioClock wie im echten Start, aber mit Fake-Synth und Fake-Uhr
    /// (Stream-Zeit in Nanosekunden).
    fn setup(channels: usize) -> (Engine<FakeSynth>, AudioClock, Arc<AtomicU64>) {
        let (producer, consumer) = RingBuffer::new(COMMAND_CAPACITY);
        let (input, output) = triple_buffer::TripleBuffer::new(&Published::default()).split();
        let engine = Engine::new(
            Transport::new(Sequencer::new(&song())),
            FakeSynth::default(),
            consumer,
            input,
            SR,
            channels,
        );
        let nanos = Arc::new(AtomicU64::new(0));
        let source = nanos.clone();
        let clock = AudioClock::new(
            producer,
            output,
            Box::new(move || source.load(Ordering::SeqCst) as f64 / 1e9),
        );
        (engine, clock, nanos)
    }

    fn set_now(nanos: &AtomicU64, s: f64) {
        nanos.store((s * 1e9).round() as u64, Ordering::SeqCst);
    }

    #[test]
    fn clock_follows_the_samples_the_engine_renders() {
        let (mut engine, clock, now) = setup(2);
        let mut data = vec![0.0; 480 * 2]; // 10 ms
        let latency = 0.020;
        clock.play();
        // Ein Callback bei t = 1,000 s; sein erstes Sample ist bei 1,020 s zu hören.
        set_now(&now, 1.0);
        engine.process(&mut data, 1.0 + latency, latency);
        // Vor dem Hörbeginn steht die Roll noch bei 0 (sie wartet auf den Ton) …
        set_now(&now, 1.010);
        assert_eq!(clock.position(), 0.0);
        // … danach läuft sie mit dem Ton.
        set_now(&now, 1.025);
        assert!((clock.position() - 0.005).abs() < 1e-9);
        // Nächster Callback: Position = gerenderte Samples (480 Frames = 10 ms).
        engine.process(&mut data, 1.030 + latency, latency);
        set_now(&now, 1.050);
        assert!((clock.position() - 0.010).abs() < 1e-9);
        let stats = clock.stats();
        assert_eq!(stats.buffer_frames, 480);
        assert_eq!(stats.latency_s, latency);
    }

    /// Latenz länger als ein Puffer (der Normalfall): Die Position muss zwischen den Puffern
    /// gleichmäßig weiterlaufen, nicht bis zum nächsten Puffer stehen bleiben.
    #[test]
    fn clock_is_smooth_when_latency_exceeds_a_buffer() {
        let (mut engine, clock, now) = setup(2);
        let mut data = vec![0.0; 480 * 2]; // 10 ms pro Puffer
        let latency = 0.025;
        clock.play();
        let mut last = -1.0;
        for k in 0..20 {
            let t = 1.0 + 0.010 * f64::from(k);
            set_now(&now, t);
            engine.process(&mut data, t + latency, latency);
            // Zehn Abfragen pro Puffer: streng steigend, sobald der Ton läuft.
            for j in 0..10 {
                set_now(&now, t + 0.001 * f64::from(j));
                let pos = clock.position();
                let heard = (t + 0.001 * f64::from(j) - 1.0 - latency).max(0.0);
                assert!(
                    (pos - heard).abs() < 1e-9,
                    "k {k} j {j}: {pos} statt {heard}"
                );
                if heard > 0.0 {
                    assert!(pos > last, "steht still bei {pos}");
                }
                last = pos;
            }
        }
    }

    /// Die Roll bleibt bei Pause genau dort stehen, wo sie beim Klick war, auch nachdem der
    /// Audio-Thread den Befehl verarbeitet hat (vorher sprang sie um Latenz + Puffer vor).
    #[test]
    fn pause_freezes_where_the_roll_is() {
        let (mut engine, clock, now) = setup(2);
        let mut data = vec![0.0; 480 * 2]; // 10 ms
        let latency = 0.025;
        clock.play();
        for k in 0..10 {
            let t = 1.0 + 0.010 * f64::from(k);
            set_now(&now, t);
            engine.process(&mut data, t + latency, latency);
        }
        set_now(&now, 1.0957);
        let shown = clock.position();
        assert!((shown - 0.0707).abs() < 1e-9, "{shown}");
        clock.pause();
        assert_eq!(clock.position(), shown);
        set_now(&now, 1.100);
        engine.process(&mut data, 1.100 + latency, latency);
        set_now(&now, 1.200);
        assert_eq!(clock.position(), shown, "kein Sprung nach der Bestätigung");
        assert!(!clock.is_playing());
        assert_eq!(engine.transport.position(), shown);
    }

    #[test]
    fn tempo_slows_the_clock_not_the_samples() {
        let (mut engine, clock, now) = setup(2);
        let mut data = vec![0.0; 4800 * 2]; // 100 ms
        clock.set_speed(0.25);
        clock.play();
        for i in 0..10 {
            engine.process(&mut data, 0.1 * f64::from(i), 0.0);
        }
        set_now(&now, 1.0);
        assert!(
            (clock.position() - 0.25).abs() < 1e-9,
            "{}",
            clock.position()
        );
        assert_eq!(clock.speed(), 0.25);
    }

    #[test]
    fn commands_are_predicted_until_the_audio_thread_confirms() {
        let (mut engine, clock, now) = setup(2);
        set_now(&now, 5.0);
        clock.play();
        assert!(clock.is_playing(), "UI sieht Play sofort");
        set_now(&now, 5.5);
        assert!((clock.position() - 0.5).abs() < 1e-9);
        clock.seek(1.0);
        assert_eq!(clock.position(), 1.0);
        // Der Audio-Thread verarbeitet beide Befehle, ab jetzt gilt sein Anker.
        let mut data = vec![0.0; 64 * 2];
        engine.process(&mut data, 5.6, 0.1);
        assert_eq!(clock.stats().applied, 2);
        set_now(&now, 5.7);
        assert!((clock.position() - 1.1).abs() < 1e-9);
        clock.pause();
        assert!(!clock.is_playing());
    }

    #[test]
    fn engine_plays_the_song_and_fills_every_channel() {
        let (mut engine, clock, _) = setup(4);
        clock.play();
        let mut data = vec![9.0; 64 * 4];
        engine.process(&mut data, 0.0, 0.0);
        assert!(engine.synth.events.contains(&MidiEvent::NoteOn {
            channel: 0,
            key: 60,
            velocity: 100
        }));
        assert_eq!(&data[..4], &[0.25, -0.25, 0.0, 0.0]);

        let (mut mono, clock, _) = setup(1);
        clock.play();
        let mut data = vec![9.0; 64];
        mono.process(&mut data, 0.0, 0.0);
        assert!(data.iter().all(|&s| s == 0.0));
    }

    #[test]
    fn large_buffers_are_rendered_in_pieces() {
        let (mut engine, clock, _) = setup(2);
        clock.play();
        let frames = MAX_FRAMES * 2 + 100;
        let mut data = vec![0.0; frames * 2];
        engine.process(&mut data, 0.0, 0.0);
        assert!(data.iter().all(|&s| s.abs() == 0.25));
        assert!((engine.transport.position() - frames as f64 / f64::from(SR)).abs() < 1e-9);
    }

    #[test]
    fn soundfont_search_order() {
        let dir = std::env::temp_dir().join(format!("mypiano-sf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(find_soundfont(None, Some(&dir)).is_err());
        assert!(find_soundfont(None, None).is_err());
        std::fs::write(dir.join("b.SF2"), b"").unwrap();
        std::fs::write(dir.join("a.sf2"), b"").unwrap();
        std::fs::write(dir.join("0.sf3"), b"").unwrap();
        assert_eq!(find_soundfont(None, Some(&dir)).unwrap(), dir.join("a.sf2"));
        let explicit = dir.join("b.SF2");
        assert_eq!(
            find_soundfont(Some(&explicit), Some(&dir)).unwrap(),
            explicit
        );
        assert!(find_soundfont(Some(&dir.join("fehlt.sf2")), Some(&dir)).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_soundfont_is_an_error_not_a_panic() {
        let err = load_soundfont(Path::new("/nicht/da.sf2")).err().unwrap();
        assert!(err.contains("da.sf2"), "{err}");
    }

    /// Ein Gain-Befehl ändert den Anker nicht: Er darf die Bestätigung nicht aufheben (sonst
    /// liefe die Position bis zum nächsten Puffer über die Vorhersage) und muss trotzdem beim
    /// Sequencer ankommen.
    #[test]
    fn voice_gain_reaches_the_engine_without_touching_the_anchor() {
        let (mut engine, clock, now) = setup(2);
        let mut data = vec![0.0; 480 * 2];
        clock.play();
        set_now(&now, 1.0);
        engine.process(&mut data, 1.0, 0.0);
        set_now(&now, 1.005);
        let before = clock.position();
        clock.set_voice_gain(0, 0.0);
        assert!(
            clock.side().confirmed().is_some(),
            "Bestätigung bleibt gültig"
        );
        assert_eq!(clock.position(), before, "kein Sprung");
        engine.process(&mut data, 1.010, 0.0);
        assert_eq!(engine.transport.sequencer().voice_gain(0), Some(0.0));
        assert!(
            engine.synth.events.contains(&MidiEvent::NoteOff {
                channel: 0,
                key: 60
            }),
            "klingende Note der Stimme verstummt"
        );
    }

    /// Die Anzeige mit Loop: In jedem Moment genau die Stelle, die gerade zu hören ist,
    /// gefaltet; nie hinter B, und zwischen zwei Abfragen nur vorwärts (außer genau beim
    /// Umbruch, dann um eine Loop-Länge zurück). Latenz länger als ein Puffer, also wird auch
    /// rückwärts über den Umbruch extrapoliert. Mit Originaltempo und 25 %.
    #[test]
    fn display_extrapolates_across_the_loop_end() {
        for speed in [1.0, 0.25] {
            let (mut engine, clock, now) = setup(2);
            let mut data = vec![0.0; 480 * 2]; // 10 ms pro Puffer
            let latency = 0.025;
            let l = LoopSpan::new(0.5, 0.75).unwrap();
            clock.set_speed(speed);
            clock.set_loop(Some(l));
            clock.play();
            let mut last: Option<f64> = None;
            let mut wraps = 0;
            for k in 0..1200 {
                let t = 1.0 + 0.010 * f64::from(k);
                set_now(&now, t);
                engine.process(&mut data, t + latency, latency);
                for j in 0..10 {
                    let at = t + 0.001 * f64::from(j);
                    set_now(&now, at);
                    let pos = clock.position();
                    let heard = l.fold(((at - 1.0 - latency) * speed).max(0.0));
                    // Genau auf B darf Rundung A oder knapp vor B ergeben (gleiche Stelle).
                    let diff = (pos - heard).abs();
                    assert!(
                        diff < 1e-6 || (l.len() - diff).abs() < 1e-6,
                        "Tempo {speed}, k {k} j {j}: {pos} statt {heard}"
                    );
                    assert!(pos < l.end, "hinter B: {pos}");
                    if let Some(prev) = last
                        && pos < prev
                    {
                        wraps += 1;
                        let back = prev - pos;
                        assert!(
                            (back - l.len()).abs() < 0.002,
                            "Sprung {prev} → {pos} ist kein Umbruch"
                        );
                    }
                    last = Some(pos);
                }
            }
            // 12 s Wiedergabe: Originaltempo 11,9 s Song ≙ 45 Umbrüche, 25 %: 2,9 s ≙ 9.
            let expected = ((12.0 - latency) * speed - 0.75) / 0.25;
            assert_eq!(wraps, expected.floor() as usize + 1, "Tempo {speed}");
            // Der Sequencer steht da, wo die (gefaltete) Anzeige in Latenz + Puffer sein wird.
            assert!(clock.is_looping());
            assert!(l.contains(engine.transport.position()));
        }
    }

    /// Loop setzen während der Wiedergabe: Die Vorhersage faltet sofort, die Bestätigung
    /// danach springt nicht.
    #[test]
    fn setting_a_loop_is_predicted_and_confirmed_without_a_jump() {
        let (mut engine, clock, now) = setup(2);
        let mut data = vec![0.0; 480 * 2];
        clock.play();
        for k in 0..60 {
            let t = 1.0 + 0.010 * f64::from(k);
            set_now(&now, t);
            engine.process(&mut data, t, 0.0);
        }
        set_now(&now, 1.595);
        let before = clock.position();
        assert!((before - 0.595).abs() < 1e-9, "{before}");
        let l = LoopSpan::new(0.25, 0.6).unwrap();
        clock.set_loop(Some(l));
        assert_eq!(clock.loop_span(), Some(l));
        assert!(clock.is_looping(), "vorhergesagt");
        assert!((clock.position() - before).abs() < 1e-9, "kein Sprung");
        set_now(&now, 1.598);
        assert!((clock.position() - 0.598).abs() < 1e-9);
        set_now(&now, 1.600);
        engine.process(&mut data, 1.600, 0.0);
        set_now(&now, 1.605);
        // Bestätigt: Der Sequencer war bei 0,6 = B und ist umgebrochen.
        assert!(
            (clock.position() - 0.255).abs() < 1e-9,
            "{}",
            clock.position()
        );
        assert!(clock.is_looping());
    }

    /// Echte SoundFont offline rendern (ohne Soundkarte), wenn `MYPIANO_SOUNDFONT` gesetzt ist:
    /// `MYPIANO_SOUNDFONT=… cargo test -- --ignored real_soundfont`
    #[test]
    #[ignore = "braucht eine SoundFont (MYPIANO_SOUNDFONT)"]
    fn real_soundfont_makes_sound() {
        let path = std::env::var("MYPIANO_SOUNDFONT").expect("MYPIANO_SOUNDFONT setzen");
        let font = load_soundfont(Path::new(&path)).unwrap();
        let synth = Synthesizer::new(&font.font, &SynthesizerSettings::new(48_000)).unwrap();
        let mut synth = RustySynth(synth);
        let mut t = Transport::new(Sequencer::new(&Song::click_track(2)));
        t.apply(Command::Play, &mut synth);
        let (mut l, mut r) = (vec![0.0; 4800], vec![0.0; 4800]);
        t.render(48_000.0, &mut synth, &mut l, &mut r);
        let peak = l.iter().chain(&r).fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.01, "stumm: {peak}");
        // Seek + Reset mitten im Klang: kein Panic, danach wieder Ton beim nächsten Klick.
        t.apply(Command::Seek(0.95), &mut synth);
        t.render(48_000.0, &mut synth, &mut l, &mut r);
        let peak = l.iter().chain(&r).fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.01, "nach Seek stumm: {peak}");
    }

    /// Echtes Audiogerät, **hörbar**: Klick-Spur mit Loop über 2 s (zwei Klicks), 10 Durchläufe
    /// bei Originaltempo, dann 3 bei 25 %. Tastet die AudioClock mit ~500 Hz ab: nie hinter B,
    /// rückwärts nur beim Umbruch (um eine Loop-Länge), vorwärts gleichmäßig mit der Wanduhr
    /// (kein Zucken). Zum Hören: Die Klicks müssen ohne Lücke im Takt weiterlaufen.
    /// `MYPIANO_SOUNDFONT=… cargo test --release -- --ignored --nocapture real_device_loop`
    #[test]
    #[ignore = "braucht Audiogerät und SoundFont (MYPIANO_SOUNDFONT)"]
    fn real_device_loop_runs_without_jitter() {
        let path = std::env::var("MYPIANO_SOUNDFONT").expect("MYPIANO_SOUNDFONT setzen");
        let font = load_soundfont(Path::new(&path)).expect("SoundFont laden");
        let out = start(&Song::click_track(8), font).expect("Audio starten");
        eprintln!("Gerät: {}", out.description);
        let clock = out.clock;
        std::thread::sleep(std::time::Duration::from_millis(300));
        let l = LoopSpan::new(2.0, 4.0).unwrap();
        for (speed, passes) in [(1.0, 10u32), (0.25, 3)] {
            clock.pause();
            clock.set_speed(speed);
            clock.seek(1.5);
            clock.set_loop(Some(l));
            clock.play();
            let t0 = std::time::Instant::now();
            let total = (0.5 + l.len() * f64::from(passes)) / speed + 0.1;
            let (mut last, mut last_t) = (clock.position(), 0.0);
            let (mut wraps, mut worst) = (0, 0.0f64);
            while t0.elapsed().as_secs_f64() < total {
                std::thread::sleep(std::time::Duration::from_millis(2));
                let t = t0.elapsed().as_secs_f64();
                let pos = clock.position();
                assert!(pos < l.end, "hinter B: {pos}");
                let mut step = pos - last;
                if step < 0.0 {
                    wraps += 1;
                    step += l.len();
                }
                // Abweichung vom gleichmäßigen Lauf, in Echtzeit-ms (erst nach dem Start).
                if last > 1.5 + 0.05 {
                    let err = (step / speed - (t - last_t)).abs() * 1000.0;
                    worst = worst.max(err);
                }
                (last, last_t) = (pos, t);
            }
            eprintln!(
                "Tempo {speed}: {wraps} Umbrüche, größte Abweichung vom gleichmäßigen Lauf \
                 {worst:.2} ms, Latenz {:.1} ms, Puffer {} Frames",
                clock.stats().latency_s * 1000.0,
                clock.stats().buffer_frames
            );
            // Start bei 1,5 s: erster Umbruch nach 0,5 s, dann einer nach jedem vollen Durchlauf.
            assert_eq!(wraps, passes + 1, "Tempo {speed}");
            assert!(worst < 2.0, "Zucken: {worst:.2} ms");
        }
        clock.pause();
    }

    /// Echtes Audiogerät, aber stumm (leerer Song): misst Puffer und Latenz und prüft, dass
    /// die AudioClock mit der echten Zeit läuft.
    /// `MYPIANO_SOUNDFONT=… cargo test -- --ignored --nocapture real_device`
    #[test]
    #[ignore = "braucht Audiogerät und SoundFont (MYPIANO_SOUNDFONT)"]
    fn real_device_clock_runs_in_real_time() {
        let path = std::env::var("MYPIANO_SOUNDFONT").expect("MYPIANO_SOUNDFONT setzen");
        let font = load_soundfont(Path::new(&path)).expect("SoundFont laden");
        let out = start(&Song::empty(), font).expect("Audio starten");
        eprintln!("Gerät: {}", out.description);
        let clock = out.clock;
        std::thread::sleep(std::time::Duration::from_millis(300));
        clock.play();
        let t0 = std::time::Instant::now();
        let mut latencies = Vec::new();
        let mut frames = Vec::new();
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let p = clock.stats();
            latencies.push(p.latency_s);
            frames.push(p.buffer_frames);
            let wall = t0.elapsed().as_secs_f64();
            eprintln!(
                "wall {wall:.3} s  clock {:.3} s  Δ {:+.1} ms  Puffer {} Frames  Latenz {:.2} ms",
                clock.position(),
                (clock.position() - wall) * 1000.0,
                p.buffer_frames,
                p.latency_s * 1000.0
            );
        }
        let wall = t0.elapsed().as_secs_f64();
        let pos = clock.position();
        // Die Uhr läuft mit der echten Zeit, nur um die Ausgabelatenz (+ einen Puffer) versetzt.
        let lag = wall - pos;
        let max_latency = latencies.iter().cloned().fold(0.0, f64::max);
        assert!(lag >= -0.002 && lag < max_latency + 0.05, "lag {lag}");
        assert!(frames.iter().all(|&f| f > 0));
    }
}
