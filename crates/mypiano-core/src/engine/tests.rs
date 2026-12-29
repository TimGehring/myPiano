//! Engine und AudioClock mit Fake-Synth und Fake-Uhr, ohne Soundkarte.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::playback::{Clock, LoopSpan, MidiEvent, Sequencer, Synth, Transport};
use crate::practice::WaitPlan;
use crate::song::Song;

use super::*;

use crate::song::{Note, SongInfo, Voice};

#[derive(Default)]
pub(crate) struct FakeSynth {
    events: Vec<MidiEvent>,
    /// Rendert Stille (der Live-Synth im Test), sonst konstant ±0,25.
    silent: bool,
    /// Wie oft `render` lief (Stille-Wächter).
    renders: usize,
}

impl FakeSynth {
    fn silent() -> FakeSynth {
        FakeSynth {
            silent: true,
            ..FakeSynth::default()
        }
    }
}

impl Synth for FakeSynth {
    fn midi(&mut self, event: MidiEvent) {
        self.events.push(event);
    }
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.renders += 1;
        let level = if self.silent { 0.0 } else { 0.25 };
        left.fill(level);
        right.fill(-level);
    }
}

pub(crate) const SR: u32 = 48_000;

pub(crate) fn song() -> Song {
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
        keys: Default::default(),
        hands: None,
        hand_edits: Default::default(),
        hand_auto: Default::default(),
        voices: vec![Voice::for_test(0, 0, 1)],
        duration_s: 2.0,
        notes,
        controls: Vec::new(),
        beats: Vec::new(),
    }
}

/// Engine + AudioClock wie im echten Start, aber mit Fake-Synth und Fake-Uhr
/// (Stream-Zeit in Nanosekunden).
pub(crate) fn setup(channels: usize) -> (Engine<FakeSynth>, AudioClock, Arc<AtomicU64>) {
    let (engine_links, clock_links) = links();
    let engine = Engine::new(
        Transport::new(Sequencer::new(&song())),
        FakeSynth::default(),
        FakeSynth::silent(),
        engine_links,
        SR,
        channels,
    );
    let nanos = Arc::new(AtomicU64::new(0));
    let source = nanos.clone();
    let clock = AudioClock::new(
        clock_links,
        Arc::new(move || source.load(Ordering::SeqCst) as f64 / 1e9),
    );
    (engine, clock, nanos)
}

pub(crate) fn set_now(nanos: &AtomicU64, s: f64) {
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

// ─────────── Externes MIDI-Gerät ───────────

/// Ende zu Ende mit Fake-Ausgang: Der stille Stream bleibt die Uhr, die Note geht genau zu
/// der Stream-Zeit hinaus, an der die Anzeige sie erreicht, und mit Latenz-Ausgleich läuft
/// die Anzeige um ihn hinterher. Pause schickt All Notes Off, eigene Töne gehen sofort auf
/// ihren Kanal, das Beenden schickt All Notes Off auf alle Kanäle.
#[test]
fn an_external_device_gets_timestamped_events_and_the_display_waits_for_it() {
    use crate::midi_out::{self, FakePort, OutSink};
    let song = Song {
        notes: vec![Note {
            midi: 60,
            start_s: 0.1,
            duration_s: 0.1,
            velocity: 100,
            voice: 0,
            channel: 0,
        }],
        ..song()
    };
    let (device, used) = midi_out::device_song(&song);
    let live_channel = midi_out::live_channel(used);
    let ((song_ring, live_ring), consumers) = midi_out::rings();
    let (engine_links, clock_links) = links();
    let mut engine = Engine::new(
        Transport::new(Sequencer::with_channel_volume(&device)),
        OutSink::song(song_ring, used),
        OutSink::live(live_ring, live_channel),
        engine_links,
        SR,
        2,
    );
    let nanos = Arc::new(AtomicU64::new(0));
    let source = nanos.clone();
    let now: StreamNow = Arc::new(move || source.load(Ordering::SeqCst) as f64 / 1e9);
    let (port, log) = FakePort::new(now.clone());
    let sender = midi_out::spawn_sender(
        Box::new(port),
        consumers,
        now.clone(),
        used | (1 << live_channel),
    )
    .unwrap();
    let clock = AudioClock::keeping(clock_links, now, Some(Box::new(sender)));
    let delay = 0.012;
    clock.set_display_delay(delay);
    assert_eq!(clock.display_delay(), delay);

    let latency = 0.020;
    let mut data = vec![9.0; 480 * 2]; // 10 ms
    clock.play();
    let mut t = 1.0;
    let mut note_at = None;
    for _ in 0..30 {
        set_now(&nanos, t);
        engine.process(&mut data, t + latency, latency);
        assert!(data.iter().all(|&x| x == 0.0), "still");
        // Der Sende-Thread holt ab, was fällig ist (er schaut mindestens jede ms). Ist die Note
        // fällig, warten, bis sie abgeholt ist: Unter Windows weckt `park_timeout` nur im
        // Raster des System-Timers (~15,6 ms), 4 ms reichten dort nicht (CI, Schritt 19).
        let due = t + 1e-9 >= 1.12;
        let start = std::time::Instant::now();
        let sent = loop {
            std::thread::sleep(std::time::Duration::from_millis(1));
            let sent = log.lock().unwrap().clone();
            let noted = sent.iter().any(|(_, b)| b[0] == 0x90);
            let waited = start.elapsed();
            if (noted || !due) && waited >= std::time::Duration::from_millis(4)
                || waited >= std::time::Duration::from_millis(200)
            {
                break sent;
            }
        };
        if let Some((at, _)) = sent.iter().find(|(_, b)| b[0] == 0x90) {
            note_at.get_or_insert(*at);
        }
        assert!(sent.iter().all(|(at, _)| *at <= t), "nichts zu früh");
        t += 0.010;
    }
    // Note bei Song 0,1 s: Sample bei 1,0 + 0,02 + 0,1 = 1,12 s Stream-Zeit. Gesendet beim
    // ersten Callback ab dann (die Fake-Uhr springt in 10-ms-Schritten).
    let note_at = note_at.expect("Note gesendet");
    assert!((1.12..1.13).contains(&note_at), "{note_at}");
    // Die Anzeige erreicht 0,1 erst um den Ausgleich später: bei 1,12 + 0,012.
    set_now(&nanos, 1.12 + delay);
    assert!(
        (clock.position() - 0.1).abs() < 1e-9,
        "{}",
        clock.position()
    );

    clock.note_input(64, 50, true);
    clock.pause();
    set_now(&nanos, t);
    engine.process(&mut data, t + latency, latency);
    set_now(&nanos, t + latency + 0.001);
    std::thread::sleep(std::time::Duration::from_millis(30));
    drop(clock);
    let sent: Vec<Vec<u8>> = log.lock().unwrap().iter().map(|e| e.1.clone()).collect();
    let live = 0x90 | live_channel;
    assert!(sent.contains(&vec![live, 64, 50]), "eigener Ton: {sent:?}");
    let n = sent.len();
    let off_live = vec![0xb0 | live_channel, 123, 0];
    assert_eq!(
        sent[n - 2..],
        [vec![0xb0, 123, 0], off_live.clone()],
        "Beenden: All Notes Off auf Song- und eigenem Kanal: {sent:?}"
    );
    assert!(
        sent[..n - 2].contains(&vec![0xb0, 123, 0]),
        "Pause: All Notes Off: {sent:?}"
    );
}

/// Lautstärke pro Stimme am MIDI-Ausgang: Der Regler wird über die Uhr zu CC7 auf dem Kanal
/// der Stimme (Grundwert 100 × Gain), stumm zum Grundwert (stumm heißt: keine Noten), wieder
/// laut zum gemerkten Wert.
#[test]
fn voice_volume_reaches_the_external_device_as_cc7() {
    use crate::midi_out::{self, FakePort, OutSink};
    let song = Song {
        notes: vec![Note {
            midi: 60,
            start_s: 0.1,
            duration_s: 0.1,
            velocity: 100,
            voice: 0,
            channel: 0,
        }],
        ..song()
    };
    let (device, used) = midi_out::device_song(&song);
    let live_channel = midi_out::live_channel(used);
    let ((song_ring, live_ring), consumers) = midi_out::rings();
    let (engine_links, clock_links) = links();
    let mut engine = Engine::new(
        Transport::new(Sequencer::with_channel_volume(&device)),
        OutSink::song(song_ring, used),
        OutSink::live(live_ring, live_channel),
        engine_links,
        SR,
        2,
    );
    let nanos = Arc::new(AtomicU64::new(0));
    let source = nanos.clone();
    let now: StreamNow = Arc::new(move || source.load(Ordering::SeqCst) as f64 / 1e9);
    let (port, log) = FakePort::new(now.clone());
    let sender = midi_out::spawn_sender(
        Box::new(port),
        consumers,
        now.clone(),
        used | (1 << live_channel),
    )
    .unwrap();
    let clock = AudioClock::keeping(clock_links, now, Some(Box::new(sender)));
    let mut data = vec![0.0; 480 * 2];
    let mut t = 1.0;
    let mut step = |gain: Option<f32>| {
        if let Some(g) = gain {
            clock.set_voice_gain(0, g);
        }
        set_now(&nanos, t);
        engine.process(&mut data, t, 0.0);
        std::thread::sleep(std::time::Duration::from_millis(5));
        t += 0.010;
    };
    step(Some(0.35));
    step(Some(0.0));
    step(Some(0.35));
    step(None);
    let cc7 = || -> Vec<u8> {
        log.lock()
            .unwrap()
            .iter()
            .filter(|(_, b)| b[0] == 0xb0 && b[1] == 7)
            .map(|(_, b)| b[2])
            .collect()
    };
    // Warten, bis der Sende-Thread alles abgeholt hat: Unter Windows weckt `park_timeout` nur
    // im Raster des System-Timers (~15,6 ms), feste 5 ms reichten dort nicht (CI, Schritt 19).
    for _ in 0..500 {
        if cc7().len() >= 3 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(cc7(), [35, 100, 35], "Lautstärke, stumm, wieder laut");
}

// ─────────── Warte-Modus und Keyboard ───────────

pub(crate) fn wait_plan(gates: &[(f64, u8)]) -> Arc<WaitPlan> {
    Arc::new(WaitPlan::build(gates.iter().copied()))
}

/// Die Anzeige läuft nie über den Haltepunkt (auch nicht in der Extrapolation zwischen den
/// Puffern) und läuft weiter, sobald der Ton freigibt.
#[test]
fn the_clock_stops_at_the_gate_and_follows_the_release() {
    let (mut engine, clock, now) = setup(2);
    let mut data = vec![0.0; 480 * 2]; // 10 ms
    let latency = 0.025;
    clock.set_wait(Some(wait_plan(&[(0.1, 60)])));
    clock.play();
    let mut t = 1.0;
    let mut callback = |engine: &mut Engine<FakeSynth>, t: f64| {
        set_now(&now, t);
        engine.process(&mut data, t + latency, latency);
        for j in 0..10 {
            set_now(&now, t + 0.001 * f64::from(j));
            let pos = clock.position();
            assert!(pos <= 0.1 + 1e-12, "bei {t}: {pos} hinter dem Haltepunkt");
        }
    };
    for _ in 0..30 {
        callback(&mut engine, t);
        t += 0.010;
    }
    set_now(&now, t);
    assert!(
        (clock.position() - 0.1).abs() < 1e-12,
        "steht am Haltepunkt"
    );
    assert!(clock.is_playing());
    assert!(engine.transport.is_holding());
    clock.note_input(60, 80, false);
    set_now(&now, t);
    engine.process(&mut data, t + latency, latency);
    assert!(!engine.transport.is_holding());
    set_now(&now, t + latency + 0.005);
    assert!(
        (clock.position() - 0.105).abs() < 1e-9,
        "{}",
        clock.position()
    );
}

/// Der alte Plan kommt über den Rückgabe-Ring zurück und wird auf der UI-Seite freigegeben.
#[test]
fn wait_plans_travel_to_the_audio_thread_and_back() {
    let (mut engine, clock, _now) = setup(2);
    let mut data = vec![0.0; 64 * 2];
    let first = wait_plan(&[(1.0, 60)]);
    clock.set_wait(Some(first.clone()));
    assert_eq!(Arc::strong_count(&first), 3, "Test, Uhr, Ring");
    engine.process(&mut data, 0.0, 0.0);
    assert!(engine.transport.until_linear().is_finite());
    clock.set_wait(None);
    assert!(clock.wait_plan().is_none());
    engine.process(&mut data, 0.0, 0.0);
    assert_eq!(engine.transport.until_linear(), f64::INFINITY);
    let _ = clock.position(); // leert den Rückgabe-Ring
    assert_eq!(Arc::strong_count(&first), 1, "nur noch der Test hält ihn");
}

/// Holt die UI-Seite den Rückgabe-Ring nicht ab, bleibt ein alter Plan im Audio-Thread
/// liegen (wird nicht freigegeben), und neue warten im Ring, bis wieder Platz ist.
#[test]
fn a_full_trash_ring_keeps_old_plans_alive_and_new_ones_waiting() {
    let (engine_links, mut ui) = links();
    let mut engine = Engine::new(
        Transport::new(Sequencer::new(&song())),
        FakeSynth::default(),
        FakeSynth::silent(),
        engine_links,
        SR,
        2,
    );
    let mut data = vec![0.0; 64 * 2];
    let plans: Vec<_> = (0..TRASH_CAPACITY + 3)
        .map(|i| wait_plan(&[(i as f64 + 1.0, 60)]))
        .collect();
    for plan in &plans {
        ui.plans.push(Some(plan.clone())).unwrap();
        engine.process(&mut data, 0.0, 0.0);
    }
    // Plan 0 … 7 im Rückgabe-Ring, Plan 8 liegt bereit, Plan 9 ist aktiv, Plan 10 wartet.
    assert_eq!(ui.trash.slots(), TRASH_CAPACITY);
    assert!(Arc::ptr_eq(
        engine.pending_trash.as_ref().unwrap(),
        &plans[8]
    ));
    assert!(Arc::ptr_eq(
        engine.transport.waiter_plan().unwrap(),
        &plans[9]
    ));
    assert_eq!(
        ui.plans.slots(),
        PLAN_CAPACITY - 1,
        "Plan 10 wartet im Ring"
    );
    while ui.trash.pop().is_ok() {}
    engine.process(&mut data, 0.0, 0.0);
    assert!(Arc::ptr_eq(
        engine.transport.waiter_plan().unwrap(),
        &plans[10]
    ));
    assert_eq!(ui.trash.slots(), 2, "Plan 8 und 9 zurück");
}

/// Eigene Töne nur mit „über die App spielen“, Loslassen immer (nichts bleibt hängen).
#[test]
fn keyboard_notes_reach_the_live_synth_only_when_wanted() {
    let (mut engine, clock, _now) = setup(2);
    let mut data = vec![0.0; 64 * 2];
    clock.note_input(60, 100, true);
    clock.note_input(62, 90, false);
    clock.note_input(60, 0, false);
    clock.note_input(62, 0, true);
    engine.process(&mut data, 0.0, 0.0);
    assert_eq!(
        engine.live.events,
        [
            MidiEvent::NoteOn {
                channel: 0,
                key: 60,
                velocity: 100
            },
            MidiEvent::NoteOff {
                channel: 0,
                key: 60
            },
            MidiEvent::NoteOff {
                channel: 0,
                key: 62
            },
        ]
    );
    assert!(
        engine
            .synth
            .events
            .iter()
            .all(|e| !matches!(e, MidiEvent::NoteOn { key: 60 | 62, .. })),
        "nicht auf dem Song-Synth"
    );
    // Ändert den Anker nicht: keine Vorhersage nötig, Bestätigung bleibt gültig.
    assert_eq!(clock.side().sent, 0);
}

/// Haltepedal vom Keyboard: Treten nur mit „über die App spielen“, Lösen immer; nur auf dem
/// eigenen Synth, nie auf dem Song-Synth.
#[test]
fn keyboard_sustain_reaches_the_live_synth_only_when_wanted() {
    let (mut engine, clock, _now) = setup(2);
    let mut data = vec![0.0; 64 * 2];
    clock.sustain_input(127, true);
    clock.sustain_input(100, false);
    clock.sustain_input(0, false);
    engine.process(&mut data, 0.0, 0.0);
    let pedal = |value| MidiEvent::Control {
        channel: 0,
        kind: crate::song::ControlKind::Controller {
            controller: 64,
            value,
        },
    };
    assert_eq!(engine.live.events, [pedal(127), pedal(0)]);
    assert!(
        !engine.synth.events.contains(&pedal(127)),
        "nicht auf dem Song-Synth"
    );
    assert_eq!(clock.side().sent, 0, "ändert den Anker nicht");
}

/// Vorzähler über die Audio-Uhr: Vorhersage sofort im Negativen, bestätigt läuft es mit dem
/// Ton weiter, Pause im Vorlauf steht an der Startstelle, Umbrüche kommen im Anker mit.
#[test]
fn audio_clock_counts_in_and_reports_loop_passes() {
    use crate::playback::CountIn;
    use crate::song::Beat;
    let (mut engine, clock, now) = setup(2);
    let mut data = vec![0.0; 480 * 2]; // 10 ms
    let beats = Beat::regular(0.5, 4, 4.0);
    let c = CountIn::before(&beats, 0.0, 1).unwrap();
    set_now(&now, 1.0);
    clock.play_counted(c);
    assert!(clock.is_playing());
    assert_eq!(clock.position(), -2.0, "vorhergesagt");
    let mut t = 1.0;
    for _ in 0..50 {
        engine.process(&mut data, t, 0.0);
        t += 0.010;
    }
    set_now(&now, t);
    assert!(
        (clock.position() + 1.5).abs() < 1e-6,
        "{}",
        clock.position()
    );
    clock.pause();
    assert_eq!(
        clock.position(),
        0.0,
        "Pause im Vorlauf: an die Startstelle"
    );
    engine.process(&mut data, t, 0.0);
    assert_eq!(clock.position(), 0.0);
    assert_eq!(engine.transport.position(), 0.0);

    // Loop 0–0,1 s: zehn Umbrüche pro Sekunde.
    clock.set_loop(LoopSpan::new(0.0, 0.1));
    clock.play();
    for _ in 0..25 {
        engine.process(&mut data, t, 0.0);
        t += 0.010;
    }
    assert_eq!(clock.loop_passes(), 2, "0,25 s mit Loop 0–0,1 s");
}

/// Klangquellen-Wechsel während der Wiedergabe (Backlog „gehaltene Töne neu anschlagen“): Die
/// neue Uhr (eigener Synth) schlägt an der übernommenen Position genau einmal an, was dort
/// gehalten wird, wie am Loop-Anfang A; die alte lässt ihre Noten los und klingt aus. Gains, die
/// die App der neuen Uhr **vor** dem Wechsel gibt, gelten schon für den Neuanschlag.
#[test]
fn switching_the_sound_source_restrikes_held_notes_in_the_new_synth() {
    use crate::playback::SwitchClock;
    let note_on =
        |key| move |e: &&MidiEvent| matches!(e, MidiEvent::NoteOn { key: k, .. } if *k == key);
    for muted in [false, true] {
        let (mut old_engine, old_clock, old_now) = setup(2);
        let (mut new_engine, new_clock, new_now) = setup(2);
        let switch = SwitchClock::new(Arc::new(old_clock));
        let mut data = vec![0.0; 480 * 2];
        switch.play();
        // Die alte Quelle spielt 0,5 s; C4 (0–2 s) klingt.
        for i in 0..50 {
            let t = f64::from(i) * 0.010;
            set_now(&old_now, t);
            old_engine.process(&mut data, t, 0.0);
        }
        set_now(&old_now, 0.5);
        set_now(&new_now, 0.5);
        if muted {
            new_clock.set_voice_gain(0, 0.0);
        }
        let old = switch.switch_to(Arc::new(new_clock));
        old_engine.process(&mut data, 0.5, 0.0);
        new_engine.process(&mut data, 0.5, 0.0);

        assert!(!old.is_playing());
        let released = old_engine.synth.events.iter().rposition(|e| {
            *e == MidiEvent::NoteOff {
                channel: 0,
                key: 60,
            }
        });
        let struck = old_engine
            .synth
            .events
            .iter()
            .rposition(|e| note_on(60)(&e));
        assert!(
            released > struck,
            "alte Quelle lässt los: {:?}",
            old_engine.synth.events
        );

        let events = &new_engine.synth.events;
        let ons = events.iter().filter(note_on(60)).count();
        let offs = events
            .iter()
            .filter(|e| matches!(e, MidiEvent::NoteOff { .. }))
            .count();
        assert_eq!(
            ons,
            usize::from(!muted),
            "neu angeschlagen (stumm: {muted}): {events:?}"
        );
        assert_eq!(offs, 0, "kein Anschlagen und Loslassen: {events:?}");
        assert!(new_engine.transport.is_playing());
        assert!((new_engine.transport.position() - 0.5).abs() < 0.02);
    }
}

/// Ein Sprung im Stand schlägt nichts an (vorher: an und sofort wieder los, ein kurzer Ton am
/// MIDI-Gerät); Play danach schlägt die gehaltene Note an.
#[test]
fn seeking_while_paused_strikes_nothing_until_play() {
    let (mut engine, clock, _) = setup(2);
    let mut data = vec![0.0; 64 * 2];
    clock.seek(1.0);
    engine.process(&mut data, 0.0, 0.0);
    assert!(
        !engine
            .synth
            .events
            .iter()
            .any(|e| matches!(e, MidiEvent::NoteOn { .. } | MidiEvent::NoteOff { .. })),
        "{:?}",
        engine.synth.events
    );
    clock.play();
    engine.process(&mut data, 0.01, 0.0);
    assert!(engine.synth.events.contains(&MidiEvent::NoteOn {
        channel: 0,
        key: 60,
        velocity: 100
    }));
}

/// Ruhe-CPU: Im Stand liefert der Song-Synth nach dem Ausklang nur Stille. Nach 0,5 s wird er
/// nicht mehr gerendert (Nullen), und der nächste Befehl weckt ihn im selben Puffer.
#[test]
fn a_silent_paused_synth_sleeps_until_the_next_command() {
    let (mut engine, clock, _) = setup(2);
    engine.synth.silent = true;
    let mut data = vec![1.0; 480 * 2]; // 10 ms
    for _ in 0..60 {
        engine.process(&mut data, 0.0, 0.0);
    }
    let asleep = engine.synth.renders;
    for _ in 0..10 {
        engine.process(&mut data, 0.0, 0.0);
    }
    assert_eq!(engine.synth.renders, asleep, "schläft nach 0,5 s Stille");
    assert!(data.iter().all(|&x| x == 0.0), "schreibt Stille");
    // Auch ein Befehl ohne Ton (Seek im Stand) weckt ihn: Lautstärke, Reset usw. gehen an den Synth.
    clock.seek(1.0);
    engine.process(&mut data, 0.0, 0.0);
    assert!(engine.synth.renders > asleep, "ein Befehl weckt ihn");
    clock.play();
    for _ in 0..100 {
        let before = engine.synth.renders;
        engine.process(&mut data, 0.0, 0.0);
        assert!(
            engine.synth.renders > before,
            "während der Wiedergabe schläft er nie, auch bei Stille"
        );
    }
}

/// Ein Ausklang (hörbar) hält den Synth im Stand wach, auch lange nach der Pause.
#[test]
fn a_ringing_synth_keeps_rendering_while_paused() {
    let (mut engine, _clock, _) = setup(2);
    let mut data = vec![0.0; 512 * 2];
    for _ in 0..200 {
        engine.process(&mut data, 0.0, 0.0);
    }
    assert_eq!(
        engine.synth.renders,
        200 * 512 / 64,
        "rustysynth-Block (EVENT_BLOCK) je Häppchen"
    );
    assert!(data.chunks(2).all(|f| f == [0.25, -0.25]));
}

/// Der Live-Synth schläft nach 0,5 s Stille, ein Ton vom Keyboard weckt ihn sofort.
#[test]
fn the_live_synth_sleeps_until_the_keyboard_plays() {
    let (mut engine, clock, _) = setup(2);
    let mut data = vec![0.0; 480 * 2];
    for _ in 0..60 {
        engine.process(&mut data, 0.0, 0.0);
    }
    let asleep = engine.live.renders;
    engine.process(&mut data, 0.0, 0.0);
    assert_eq!(engine.live.renders, asleep);
    clock.note_input(60, 100, true);
    engine.process(&mut data, 0.0, 0.0);
    assert_eq!(engine.live.renders, asleep + 1, "ein Anschlag weckt ihn");
    assert!(engine.live.events.contains(&MidiEvent::NoteOn {
        channel: 0,
        key: 60,
        velocity: 100
    }));
}

/// Wächter (iPad, Unterbrechung durch Anruf/Siri; Stream fällt aus): Kommen keine Puffer mehr,
/// läuft die Position höchstens [`STALL_S`] über den letzten hinaus und steht dann; die Uhr
/// meldet `stalled`. Mit dem nächsten Puffer läuft sie normal weiter.
#[test]
fn a_stalled_stream_freezes_the_position_and_reports_it() {
    use crate::playback::STALL_S;
    let (mut engine, clock, now) = setup(2);
    let mut data = vec![0.0; 480 * 2]; // 10 ms
    clock.play();
    set_now(&now, 1.0);
    engine.process(&mut data, 1.0, 0.0);
    set_now(&now, 1.0 + STALL_S * 0.5);
    assert!(!clock.stalled());
    set_now(&now, 3.0);
    assert!(clock.stalled());
    let frozen = clock.position();
    assert!((frozen - STALL_S).abs() < 1e-9, "Position {frozen}");
    set_now(&now, 9.0);
    assert_eq!(
        clock.position(),
        frozen,
        "steht, statt stumm weiterzulaufen"
    );
    // Ton kommt wieder: Er setzt dort fort, wo er aufgehört hat (nach einem Puffer, 10 ms).
    engine.process(&mut data, 9.0, 0.0);
    assert!(!clock.stalled());
    assert!((clock.position() - 0.010).abs() < 1e-9);
    // Im Stand steht nichts „still“.
    clock.pause();
    engine.process(&mut data, 9.01, 0.0);
    set_now(&now, 20.0);
    assert!(!clock.stalled());
}

/// Die Stall-Regel (`STALL_S`) darf im normalen Betrieb nie greifen, auch nicht mit großen
/// Puffern und hoher Ausgabelatenz (Bluetooth: 4096 Frames ≈ 85 ms, 250 ms Latenz): Zwischen
/// zwei Puffern läuft die Position gleichmäßig weiter und gilt nie als stehend.
#[test]
fn the_stall_rule_stays_quiet_while_buffers_arrive() {
    use crate::playback::STALL_S;
    for (frames, latency) in [(480usize, 0.0), (4096, 0.020), (4096, 0.250)] {
        let (mut engine, clock, now) = setup(2);
        let mut data = vec![0.0; frames * 2];
        let period = frames as f64 / f64::from(SR);
        assert!(period < STALL_S, "Puffer {period} s");
        clock.play();
        let mut t = 1.0;
        let mut last = clock.position();
        for _ in 0..40 {
            set_now(&now, t);
            engine.process(&mut data, t + latency, latency);
            // Mehrere Blicke zwischen zwei Puffern, bis kurz vor den nächsten.
            for k in 0..=4 {
                let at = t + period * f64::from(k) / 4.0 * 0.999;
                set_now(&now, at);
                assert!(!clock.stalled(), "{frames}/{latency}: steht bei {at}");
                let pos = clock.position();
                assert!(
                    pos >= last - 1e-9,
                    "{frames}/{latency}: rückwärts {last} → {pos}"
                );
                last = pos;
            }
            t += period;
        }
        // Gelaufen ist, was gespielt wurde (abzüglich Latenz), nicht eingefroren.
        let played = 40.0 * period - latency;
        assert!(
            (last - played).abs() < period + 1e-6,
            "{frames}/{latency}: {last} statt ~{played}"
        );
    }
}

/// Ein neuer Stream (Start, neuer Song, neue SoundFont) bekommt seinen ersten Puffer oft erst
/// nach dem Öffnen des Geräts. Bis dahin gilt die Vorhersage: Sie steht nicht still und gilt
/// nicht als stehend, auch wenn das länger als `STALL_S` dauert. Ebenso direkt nach Play aus
/// einer langen Pause, solange der Befehl unterwegs ist.
#[test]
fn a_new_stream_is_not_stalled_before_its_first_buffer() {
    use crate::playback::STALL_S;
    let (mut engine, clock, now) = setup(2);
    let mut data = vec![0.0; 480 * 2];
    clock.play();
    set_now(&now, 2.0);
    assert!(!clock.stalled());
    set_now(&now, 2.0 + 4.0 * STALL_S);
    assert!(!clock.stalled(), "noch kein Puffer: nicht stehend");
    assert!(clock.position() > STALL_S, "Vorhersage läuft weiter");
    engine.process(&mut data, 3.0, 0.0);
    assert!(!clock.stalled());

    // Lange Pause (der Stream liefert weiter Puffer), dann Play: unterwegs nicht stehend,
    // nach dem ersten Puffer frisch verankert.
    clock.pause();
    let mut t = 3.01;
    for _ in 0..100 {
        engine.process(&mut data, t, 0.0);
        t += 0.010;
    }
    set_now(&now, t + 5.0);
    assert!(!clock.stalled(), "Pause steht nie „still“");
    clock.play();
    assert!(!clock.stalled(), "Befehl unterwegs");
    let before = clock.position();
    engine.process(&mut data, t + 5.0, 0.0);
    set_now(&now, t + 5.005);
    assert!(!clock.stalled());
    assert!(clock.position() >= before);
}

/// Klangquellen-Wechsel (SoundFont, MIDI-Ausgang): `SwitchClock` fragt die neue Uhr. Die alte
/// bekommt danach keine Puffer mehr (sie wird abgebaut) und darf den Wechsel nicht als
/// Unterbrechung melden; die neue startet ihren Stream, bevor sie übernimmt, und liefert weiter.
/// Auch wenn die neue erst später als `STALL_S` ihren ersten Puffer nach dem Wechsel schickt
/// (Befehl unterwegs), gilt nichts als stehend, und die Position läuft weiter.
#[test]
fn switching_the_sound_source_does_not_trip_the_stall_rule() {
    use crate::playback::{STALL_S, SwitchClock};
    for new_starts_late in [false, true] {
        let (mut old_engine, old_clock, old_now) = setup(2);
        let (mut new_engine, new_clock, new_now) = setup(2);
        let mut data = vec![0.0; 480 * 2];
        let switch = SwitchClock::new(Arc::new(old_clock));
        switch.play();
        let mut t = 0.0;
        for _ in 0..50 {
            set_now(&old_now, t);
            old_engine.process(&mut data, t, 0.0);
            t += 0.010;
        }
        // Die neue Quelle läuft schon (pausiert), bevor sie übernimmt.
        for k in 0..20 {
            new_engine.process(&mut data, t - 0.2 + f64::from(k) * 0.010, 0.0);
        }
        set_now(&old_now, t);
        set_now(&new_now, t);
        let before = switch.position();
        let old = switch.switch_to(Arc::new(new_clock));
        assert!(!switch.stalled());
        // Die alte bekommt nichts mehr; die neue erst nach `gap`.
        let gap = if new_starts_late {
            3.0 * STALL_S
        } else {
            0.010
        };
        for k in 1..=10 {
            let at = t + gap * f64::from(k) / 10.0;
            set_now(&old_now, at);
            set_now(&new_now, at);
            assert!(!switch.stalled(), "late {new_starts_late}: steht bei {at}");
        }
        new_engine.process(&mut data, t + gap, 0.0);
        set_now(&new_now, t + gap + 0.005);
        assert!(!switch.stalled());
        assert!(switch.is_playing());
        let after = switch.position();
        assert!(
            after >= before && after - before < gap + 0.02,
            "late {new_starts_late}: {before} → {after}"
        );
        // Die alte Uhr ist angehalten: Auch sie meldet keinen Stillstand.
        set_now(&old_now, t + 10.0);
        old_engine.process(&mut data, t + 0.5, 0.0);
        assert!(!old.is_playing());
        assert!(!old.stalled());
    }
}

/// Synth mit festem Pegel (rechts etwas leiser), für die Master-Stufe.
struct LevelSynth(f32);

impl Synth for LevelSynth {
    fn midi(&mut self, _event: MidiEvent) {}
    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.fill(self.0);
        right.fill(0.75 * self.0);
    }
}

fn render_level(level: f32, master: Master, channels: usize) -> Vec<f32> {
    let (engine_links, _clock_links) = links();
    let mut engine = Engine::new(
        Transport::new(Sequencer::new(&song())),
        LevelSynth(level),
        LevelSynth(level / 2.0),
        engine_links,
        SR,
        channels,
    )
    .with_master(master);
    let mut data = vec![0.0; 512 * channels];
    engine.process(&mut data, 0.0, 0.0);
    data
}

#[test]
fn master_leaves_normal_levels_bit_identical() {
    for level in [0.0, 0.1, 0.3, SOFT_CLIP_THRESHOLD / 1.5] {
        for channels in [1, 2] {
            let plain = render_level(level, Master::off(), channels);
            let limited = render_level(level, Master::built_in(1.0), channels);
            let bits = |d: &[f32]| d.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
            assert_eq!(bits(&plain), bits(&limited), "{level} / {channels}");
        }
    }
}

#[test]
fn master_keeps_loud_mixes_at_or_below_one() {
    for channels in [1, 2] {
        let plain = render_level(4.0, Master::off(), channels);
        assert!(plain.iter().any(|x| x.abs() > 1.0));
        let limited = render_level(4.0, Master::built_in(1.0), channels);
        assert!(limited.iter().all(|x| x.abs() <= 1.0));
        assert!(limited.iter().any(|x| x.abs() > 0.99));
    }
}

#[test]
fn output_gain_reaches_the_master_without_touching_the_anchor() {
    for (master, expected) in [(Master::built_in(1.0), 0.125), (Master::off(), 0.25)] {
        let (engine_links, clock_links) = links();
        let mut engine = Engine::new(
            Transport::new(Sequencer::new(&song())),
            FakeSynth::default(),
            FakeSynth::silent(),
            engine_links,
            SR,
            2,
        )
        .with_master(master);
        let clock = AudioClock::new(clock_links, Arc::new(|| 0.0));
        let mut data = vec![0.0; 512 * 2];
        engine.process(&mut data, 0.0, 0.0);
        let applied = clock.stats().applied;
        clock.set_output_gain(0.5);
        // Die Rampe (50 ms = 2400 Frames) ist nach fünf Puffern durch.
        for i in 1..=6 {
            engine.process(&mut data, f64::from(i) * 512.0 / f64::from(SR), 0.0);
        }
        assert_eq!(
            clock.stats().applied,
            applied,
            "zählt nicht als Befehl mit Anker"
        );
        assert!((data[0] - expected).abs() < 1e-6, "{}", data[0]);
        assert!((data[1] + expected).abs() < 1e-6, "{}", data[1]);
    }
}
