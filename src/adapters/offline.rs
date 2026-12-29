//! Offline rendern, ohne Soundkarte: derselbe Weg wie der Stream (`midi_out::mixing_sequencer`
//! → `Engine` mit zwei rustysynth-Synths), nur schneller als Echtzeit. Für die Lautheits-Messung
//! einer SoundFont und für Tests ([[0028-limiter-und-lautstaerke-ausgleich]]).

use rustysynth::{Synthesizer, SynthesizerSettings};

use crate::adapters::soundfont_synth::{LoadedFont, RustySynth};
use crate::engine::{Engine, Master, links};
use crate::playback::{Command, Transport};
use crate::song::Song;

/// Frames pro Durchgang, wie ein typischer cpal-Puffer.
pub const BLOCK_FRAMES: usize = 512;

/// Ausklang nach dem letzten Ton (Hall, Release).
const TAIL_S: f64 = 2.0;

/// Spielt `song` mit `font` von vorn bis zum Ende samt Ausklang und gibt jeden Durchgang
/// (Stereo, verschränkt, [`BLOCK_FRAMES`] Frames) an `sink`.
pub fn render(
    song: &Song,
    font: &LoadedFont,
    sample_rate: u32,
    master: Master,
    mut sink: impl FnMut(&[f32]),
) -> Result<(), String> {
    let settings = SynthesizerSettings::new(sample_rate as i32);
    let synth = |_| {
        Synthesizer::new(&font.font, &settings)
            .map(RustySynth::new)
            .map_err(|e| format!("Synthesizer: {e:?}"))
    };
    let (mut song_synth, live) = (synth(0)?, synth(1)?);
    let (sequencer, _) = crate::midi_out::mixing_sequencer(song);
    let mut transport = Transport::new(sequencer);
    transport.apply(Command::Play, &mut song_synth);
    // Die UI-Seite der Ringe bleibt ungenutzt: Es kommen keine Befehle mehr.
    let (engine_links, _clock_links) = links();
    let mut engine =
        Engine::new(transport, song_synth, live, engine_links, sample_rate, 2).with_master(master);
    let total = ((song.duration_s + TAIL_S) * f64::from(sample_rate)).ceil() as usize;
    let mut data = vec![0.0; BLOCK_FRAMES * 2];
    let mut done = 0;
    while done < total {
        let t = done as f64 / f64::from(sample_rate);
        engine.process(&mut data, t, 0.0);
        sink(&data);
        done += BLOCK_FRAMES;
    }
    Ok(())
}
