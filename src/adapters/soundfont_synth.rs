//! Adapter rustysynth: SoundFont laden, Synthesizer als [`Synth`].

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustysynth::{SoundFont, Synthesizer};

use crate::playback::{MidiEvent, Synth};
use crate::song::ControlKind;

/// rustysynth als [`Synth`].
pub struct RustySynth {
    synth: Synthesizer,
    defer: PedalDefer,
}

impl RustySynth {
    pub fn new(synth: Synthesizer) -> RustySynth {
        RustySynth {
            synth,
            defer: PedalDefer::default(),
        }
    }
}

/// rustysynth prüft ein gelöstes Pedal erst, wenn es den nächsten Block (64 Samples) rechnet
/// (`Voice::release_if_necessary`). Kommt „Pedal hoch“ und gleich wieder „runter“ im selben
/// Augenblick (Loop-Umbruch: lösen, dann Stand bei A), sähe es das Lösen nie, und die
/// losgelassenen Töne klängen weiter. Deshalb wartet ein Treten nach einem Lösen auf demselben
/// Kanal, bis ein Block gerechnet ist. Gilt für Haltepedal (CC64) und Sostenuto (CC66).
#[derive(Debug, Default)]
pub(crate) struct PedalDefer {
    /// Bit `2·Kanal + Pedal`: seit dem letzten gerechneten Block gelöst.
    lifted: u32,
    /// Zurückgestelltes Treten pro Kanal und Pedal.
    pending: [[Option<u8>; 2]; 16],
    /// Gerenderte Samples seit dem letzten Lösen (ab einer Blocklänge ist ein Block gerechnet).
    since_lift: usize,
}

impl PedalDefer {
    fn index(controller: u8) -> Option<usize> {
        match controller {
            64 => Some(0),
            66 => Some(1),
            _ => None,
        }
    }

    /// Ein Pedal-Wert kommt. `true` = jetzt an den Synth, `false` = zurückgestellt.
    pub(crate) fn pass(&mut self, channel: u8, controller: u8, value: u8) -> bool {
        let (Some(i), true) = (Self::index(controller), channel < 16) else {
            return true;
        };
        let bit = 1u32 << (u32::from(channel) * 2 + i as u32);
        let slot = &mut self.pending[usize::from(channel)][i];
        if value < 64 {
            // Ab jedem Lösen neu zählen: Erst ein ganzer Block danach hat es sicher gesehen.
            self.since_lift = 0;
            self.lifted |= bit;
            *slot = None;
            true
        } else if self.lifted & bit != 0 {
            *slot = Some(value);
            false
        } else {
            true
        }
    }

    /// Wie viele der nächsten `len` Samples noch vor dem Nachholen zu rendern sind (`len`, wenn
    /// nichts wartet).
    pub(crate) fn until_due(&self, len: usize, block: usize) -> usize {
        if self.lifted == 0 {
            len
        } else {
            len.min(block.saturating_sub(self.since_lift))
        }
    }

    /// `n` Samples sind gerendert. Ist seit dem Lösen ein Block voll, kommen die zurückgestellten
    /// Werte als (Kanal, Controller, Wert) heraus.
    pub(crate) fn rendered(&mut self, n: usize, block: usize, mut f: impl FnMut(u8, u8, u8)) {
        if self.lifted == 0 {
            return;
        }
        self.since_lift += n;
        if self.since_lift < block {
            return;
        }
        self.lifted = 0;
        for (channel, pedals) in self.pending.iter_mut().enumerate() {
            for (i, slot) in pedals.iter_mut().enumerate() {
                if let Some(value) = slot.take() {
                    f(channel as u8, [64, 66][i], value);
                }
            }
        }
    }
}

impl Synth for RustySynth {
    fn midi(&mut self, event: MidiEvent) {
        let s = &mut self.synth;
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
                        if !self.defer.pass(channel, controller, value) {
                            return;
                        }
                        (0xB0, i32::from(controller), i32::from(value))
                    }
                    ControlKind::PitchBend(v) => (0xE0, i32::from(v & 0x7f), i32::from(v >> 7)),
                };
                s.process_midi_message(channel.into(), command, d1, d2);
            }
            MidiEvent::Reset => {
                s.reset();
                self.defer = PedalDefer::default();
            }
            // Nur fürs externe Gerät: Der Sequencer hat schon alles losgelassen bzw. stellt
            // die Instrumente selbst wieder her.
            MidiEvent::Chase | MidiEvent::AllNotesOff => {}
        }
    }

    fn render(&mut self, left: &mut [f32], right: &mut [f32]) {
        let block = self.synth.get_block_size();
        let first = self.defer.until_due(left.len(), block);
        self.synth.render(&mut left[..first], &mut right[..first]);
        let synth = &mut self.synth;
        self.defer
            .rendered(first, block, |channel, controller, value| {
                synth.process_midi_message(
                    channel.into(),
                    0xB0,
                    i32::from(controller),
                    i32::from(value),
                );
            });
        if first < left.len() {
            self.synth.render(&mut left[first..], &mut right[first..]);
        }
    }
}

/// Eine geladene SoundFont mit Dateinamen (Wahl und Beschreibung) und Pfad. Wird für jeden
/// Song wiederverwendet, siehe [`start`].
#[derive(Clone)]
pub struct LoadedFont {
    pub font: Arc<SoundFont>,
    pub name: String,
    pub path: PathBuf,
    /// SHA-256 der Datei (hex), wenn beim Laden gerechnet oder aus der Bibliothek bekannt;
    /// Schlüssel des Lautstärke-Ausgleichs.
    pub sha256: Option<String>,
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
    load(path, false)
}

/// Wie [`load_soundfont`], rechnet dabei den SHA-256 der Datei mit (derselbe Lesedurchgang).
pub fn load_soundfont_hashed(path: &Path) -> Result<LoadedFont, String> {
    load(path, true)
}

/// Reicht die Bytes durch und hasht sie dabei.
struct Hashing<R> {
    inner: R,
    sha: rune_sha::Sha256,
}

impl<R: Read> Read for Hashing<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.sha.update(&buf[..n]);
        Ok(n)
    }
}

fn load(path: &Path, hash: bool) -> Result<LoadedFont, String> {
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let file = File::open(path).map_err(|e| format!("{name}: {e}"))?;
    let unreadable = |e: rustysynth::SoundFontError| {
        (crate::i18n::current().errors.unreadable_sf2)(&name, &format!("{e:?}"))
    };
    let (font, sha256) = if hash {
        let mut reader = Hashing {
            inner: BufReader::new(file),
            sha: rune_sha::Sha256::new(),
        };
        let font = SoundFont::new(&mut reader).map_err(unreadable)?;
        // Was rustysynth nicht gelesen hat (Reste hinter dem letzten Chunk), zählt mit.
        std::io::copy(&mut reader, &mut std::io::sink()).map_err(|e| format!("{name}: {e}"))?;
        (font, Some(rune_sha::hex_lower(&reader.sha.finalize())))
    } else {
        let font = SoundFont::new(&mut BufReader::new(file)).map_err(unreadable)?;
        (font, None)
    };
    Ok(LoadedFont {
        font: Arc::new(font),
        name,
        path: path.to_path_buf(),
        sha256,
    })
}
