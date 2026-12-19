//! Tests mit echter SoundFont, echtem Gerät oder Datei (meist ignoriert, siehe docs/architecture.md).

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rustysynth::{Synthesizer, SynthesizerSettings};

use crate::playback::{Clock, Command, LoopSpan, Sequencer, Transport};
use crate::song::Song;

use super::cpal_output::*;
use super::soundfont_synth::*;

#[test]
fn missing_soundfont_is_an_error_not_a_panic() {
    let err = load_soundfont(Path::new("/nicht/da.sf2")).err().unwrap();
    assert!(err.contains("da.sf2"), "{err}");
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

/// Echtes MIDI-Gerät, **hörbar**: vier Klicks (Woodblock) über den stillen Stream an
/// `MYPIANO_MIDI_OUT`, nur mit Sicherheitsfilter (`MYPIANO_MIDI_SAFE=1`). Hört dabei am
/// gleichnamigen Eingang mit, ob das Gerät gesendete Noten zurückschickt (Echo).
/// `MYPIANO_MIDI_SAFE=1 MYPIANO_MIDI_OUT="MB PRO.DX" cargo test -- --ignored --nocapture real_midi`
#[test]
#[ignore = "braucht Audiogerät und MIDI-Gerät (MYPIANO_MIDI_OUT, MYPIANO_MIDI_SAFE=1)"]
fn real_midi_output_plays_clicks() {
    assert_eq!(
        std::env::var("MYPIANO_MIDI_SAFE").as_deref(),
        Ok("1"),
        "nur mit Sicherheitsfilter"
    );
    let port = std::env::var("MYPIANO_MIDI_OUT").expect("MYPIANO_MIDI_OUT setzen");
    let echoes = Arc::new(AtomicU64::new(0));
    let counter = echoes.clone();
    let input = midir::MidiInput::new("myPiano Echo-Test").unwrap();
    let listen = input
        .ports()
        .into_iter()
        .find(|p| input.port_name(p).is_ok_and(|n| n == port))
        .map(|p| {
            input
                .connect(
                    &p,
                    "echo",
                    move |_, bytes, _| {
                        crate::input::parse(bytes, |m| {
                            if m.velocity > 0 {
                                counter.fetch_add(1, Ordering::Relaxed);
                            }
                        })
                    },
                    (),
                )
                .unwrap()
        });
    let out = start_midi(
        &Song::click_track(4),
        &port,
        crate::adapters::midir_out::open_port,
    )
    .expect("MIDI starten");
    eprintln!("Gerät: {}", out.description);
    let clock = out.clock;
    std::thread::sleep(std::time::Duration::from_millis(300));
    clock.play();
    std::thread::sleep(std::time::Duration::from_millis(3600));
    clock.pause();
    std::thread::sleep(std::time::Duration::from_millis(200));
    drop(clock);
    std::thread::sleep(std::time::Duration::from_millis(300));
    drop(listen);
    eprintln!(
        "Echo am Eingang „{port}“: {} Note-On",
        echoes.load(Ordering::Relaxed)
    );
}
