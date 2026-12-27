//! Adapter rustysynth: SoundFont laden, Synthesizer als [`Synth`].

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustysynth::{SoundFont, Synthesizer};

use crate::playback::{MidiEvent, Synth};
use crate::song::ControlKind;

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
            // Nur fürs externe Gerät: Der Sequencer hat schon alles losgelassen bzw. stellt
            // die Instrumente selbst wieder her.
            MidiEvent::Chase | MidiEvent::AllNotesOff => {}
        }
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.0.render(left, right);
    }
}

/// Eine geladene SoundFont mit Dateinamen (Wahl und Beschreibung) und Pfad. Wird für jeden
/// Song wiederverwendet, siehe [`start`].
#[derive(Clone)]
pub struct LoadedFont {
    pub font: Arc<SoundFont>,
    pub name: String,
    pub path: PathBuf,
}

impl LoadedFont {
    /// (Bank, Programm) aller Presets.
    pub fn presets(&self) -> Vec<(i32, i32)> {
        self.font
            .get_presets()
            .iter()
            .map(|p| (p.get_bank_number(), p.get_patch_number()))
            .collect()
    }
}

/// Liest eine SF2-Datei. Fehler als lesbarer Text.
pub fn load_soundfont(path: &Path) -> Result<LoadedFont, String> {
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let file = File::open(path).map_err(|e| format!("{name}: {e}"))?;
    let font = SoundFont::new(&mut BufReader::new(file))
        .map_err(|e| (crate::i18n::current().errors.unreadable_sf2)(&name, &format!("{e:?}")))?;
    Ok(LoadedFont {
        font: Arc::new(font),
        name,
        path: path.to_path_buf(),
    })
}
