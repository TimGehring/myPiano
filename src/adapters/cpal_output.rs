//! Adapter cpal: Standard-Ausgabegerät öffnen, im Callback die [`Engine`] laufen lassen, die
//! Uhr des Streams als [`StreamNow`] hereinreichen. Startet den Ton mit SoundFont ([`start`])
//! oder still als Uhr für einen MIDI-Ausgang ([`start_midi`]).

use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rustysynth::{Synthesizer, SynthesizerSettings};

use crate::adapters::soundfont_synth::{LoadedFont, RustySynth};
use crate::engine::{AudioClock, ClockLinks, Engine, Master, StreamNow, links};
use crate::playback::{Sequencer, Synth, Transport};
use crate::song::Song;

// ───────────────────────────── SoundFont & Start ─────────────────────────────

fn stream_seconds(t: cpal::StreamInstant) -> f64 {
    t.as_nanos() as f64 / 1e9
}

/// Laufende Audio-Ausgabe.
pub struct AudioOutput {
    pub clock: Arc<AudioClock>,
    pub description: String,
    pub font: LoadedFont,
    /// Instrumente des Songs, die in der SoundFont fehlen (spielen mit Programm 0).
    pub missing: Vec<String>,
}

/// Öffnet das Standard-Ausgabegerät und startet einen Stream für `song` (Ton läuft, Wiedergabe
/// pausiert). Für einen neuen Song gibt es einen neuen Stream mit derselben SoundFont. Der alte
/// Stream endet, wenn seine `AudioClock` fällt, und das passiert nie im Callback. Jeder Fehler
/// kommt als lesbarer Text zurück, nie als Panic.
/// `gain` ist der Lautstärke-Ausgleich der SoundFont (linear), er gilt vom ersten Sample an.
pub fn start(song: &Song, font: LoadedFont, gain: f32) -> Result<AudioOutput, String> {
    // Lautstärke pro Stimme über CC7 auf eigenen Kanälen, nicht über die Velocity (die würde
    // Klangfarbe und Dynamik verändern), wie am MIDI-Ausgang.
    let (sequencer, _) = crate::midi_out::mixing_sequencer(song);
    let stream = open_stream(&font.name, Master::built_in(gain), |sample_rate| {
        let settings = SynthesizerSettings::new(sample_rate as i32);
        let synth =
            Synthesizer::new(&font.font, &settings).map_err(|e| format!("Synthesizer: {e:?}"))?;
        // Zweiter Synth für das Keyboard: dieselbe SoundFont (geteilt), Kanal 0 = Klavier.
        let live =
            Synthesizer::new(&font.font, &settings).map_err(|e| format!("Synthesizer: {e:?}"))?;
        Ok((sequencer, RustySynth::new(synth), RustySynth::new(live)))
    })?;
    let description = format!("{}, {}", stream.description, font.name);
    let missing = crate::soundfonts::missing_instruments(
        &song.voices,
        &font.presets(),
        crate::i18n::current_lang(),
    );
    Ok(AudioOutput {
        clock: Arc::new(AudioClock::new(stream.links, stream.now)),
        description,
        font,
        missing,
    })
}

/// Laufende Ausgabe an ein externes MIDI-Gerät.
pub struct MidiOutput {
    pub clock: Arc<AudioClock>,
    pub description: String,
}

/// Wie [`start`], aber die Klangquelle ist der MIDI-Ausgang `port`: Der Audio-Stream läuft
/// still weiter und bleibt die Uhr, die Ereignisse gehen mit Zeitstempel an den Sende-Thread
/// ([`crate::midi_out`]). `open` öffnet den Ausgang (im Fenster midir, in Tests ein Fake).
pub fn start_midi(
    song: &Song,
    port: &str,
    open: impl FnOnce(&str) -> Result<Box<dyn crate::midi_out::MidiPort>, String>,
) -> Result<MidiOutput, String> {
    use crate::midi_out::{self, OutSink};
    let device_port = open(port)?;
    let (sequencer, used) = midi_out::mixing_sequencer(song);
    let live_channel = midi_out::live_channel(used);
    let ((song_ring, live_ring), consumers) = midi_out::rings();
    let stream = open_stream(port, Master::off(), move |_| {
        Ok((
            sequencer,
            OutSink::song(song_ring, used),
            OutSink::live(live_ring, live_channel),
        ))
    })?;
    let sender = midi_out::spawn_sender(
        device_port,
        consumers,
        stream.now.clone(),
        used | (1 << live_channel),
    )?;
    Ok(MidiOutput {
        clock: Arc::new(AudioClock::keeping(
            stream.links,
            stream.now,
            Some(Box::new(sender)),
        )),
        description: format!("{} (still, Uhr), MIDI-Ausgang {port}", stream.description),
    })
}

/// Ein laufender Stream: UI-Seite der Ringe, Uhr, Beschreibung des Geräts.
struct OpenStream {
    links: ClockLinks,
    now: StreamNow,
    description: String,
}

/// Öffnet das Standard-Ausgabegerät und startet den Stream. `make` bekommt die Sample-Rate und
/// liefert Sequencer, Song-Synth und Live-Synth. `label` benennt den Stream in der Messung
/// (`MYPIANO_PERF`, siehe `perf`). `master` ist die Stufe am Ausgang: weicher Clipper für den
/// eingebauten Klang, keine für einen MIDI-Ausgang.
fn open_stream<S: Synth + Send + 'static>(
    label: &str,
    master: Master,
    make: impl FnOnce(u32) -> Result<(Sequencer, S, S), String>,
) -> Result<OpenStream, String> {
    let t = &crate::i18n::current().errors;
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or(t.no_audio_device)?;
    let supported = device
        .default_output_config()
        .map_err(|e| (t.audio_device)(&e.to_string()))?;
    if supported.sample_format() != cpal::SampleFormat::F32 {
        return Err((t.sample_format)(&supported.sample_format().to_string()));
    }
    let config: cpal::StreamConfig = supported.into();
    let sample_rate = config.sample_rate;
    let channels = usize::from(config.channels);
    let (seq, synth, live) = make(sample_rate)?;

    let (engine_links, clock_links) = links();
    let mut engine = Engine::new(
        Transport::new(seq),
        synth,
        live,
        engine_links,
        sample_rate,
        channels,
    )
    .with_master(master);

    // Messung: Dauer pro Callback, allokationsfrei (nur mit `MYPIANO_PERF`).
    let probe = crate::perf::CallbackStats::new(label, sample_rate).map(crate::perf::StreamProbe);
    let mut last_start: Option<std::time::Instant> = None;
    let stream = device
        .build_output_stream(
            config,
            move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
                let started = probe.as_ref().map(|_| std::time::Instant::now());
                let ts = info.timestamp();
                let latency = ts.playback.duration_since(ts.callback).as_secs_f64();
                engine.process(data, stream_seconds(ts.playback), latency);
                if let (Some(probe), Some(started)) = (&probe, started) {
                    let gap = last_start.map(|l| started.duration_since(l));
                    last_start = Some(started);
                    probe.0.record(
                        data.len() / channels,
                        started.elapsed(),
                        gap,
                        engine.is_playing(),
                    );
                }
            },
            |err| {
                eprintln!("Audio: {err}");
                crate::perf::event("audio_error", &[], &[("error", &err.to_string())]);
            },
            None,
        )
        .map_err(|e| format!("Audio-Stream: {e}"))?;
    stream.play().map_err(|e| format!("Audio-Stream: {e}"))?;

    let device_name = device
        .description()
        .map(|d| d.name().to_owned())
        .unwrap_or_else(|_| "?".into());
    let description = format!("{device_name}, {sample_rate} Hz, {channels} Kanäle");
    let stream = Mutex::new(stream);
    let now: StreamNow = Arc::new(move || {
        let stream = stream.lock().unwrap_or_else(|e| e.into_inner());
        stream_seconds(stream.now())
    });
    Ok(OpenStream {
        links: clock_links,
        now,
        description,
    })
}
