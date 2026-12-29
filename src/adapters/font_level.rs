//! Lautstärke-Ausgleich einer SoundFont messen ([[loudness]],
//! [[0028-limiter-und-lautstaerke-ausgleich]]): das eingebettete Referenzstück offline über die
//! Engine rendern und die Lautheit nach BS.1770 nehmen. Läuft im Hintergrund beim ersten Laden.

use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::engine::Master;
use crate::library::FontStamp;
use crate::loudness::Meter;
use crate::song::Song;

use super::offline;
use super::soundfont_synth::LoadedFont;

/// Referenzstück: Klavier + Band in drei Dynamikstufen (`examples/make_loudness_ref_mid.rs`).
pub const REFERENCE_MIDI: &[u8] = include_bytes!("../../assets/midi/loudness-ref.mid");

/// Version von Referenzstück und Messung. Hochzählen, wenn sich eins ändert: Dann wird jede
/// SoundFont neu gemessen (die Nachjustierung bleibt).
pub const METHOD: u32 = 1;

/// Lautheit des Referenzstücks mit GeneralUser GS 2.0 (`GeneralUser-GS.sf2`, 32 319 396
/// Bytes) auf diesem Weg. Ziel des Ausgleichs: GeneralUser bekommt 0 dB. Geprüft von
/// `loudness_reference_matches_generaluser` (ignoriert, braucht die Datei).
pub const REFERENCE_LUFS: f64 = -22.96;

/// Sample-Rate der Messung (unabhängig vom Gerät).
const SAMPLE_RATE: u32 = 48_000;

/// Lautheit (LUFS) des Referenzstücks mit `font`.
pub fn measure(font: &LoadedFont) -> Result<f64, String> {
    let song = Song::from_bytes(REFERENCE_MIDI).map_err(|e| format!("Referenzstück: {e:?}"))?;
    measure_song(&song, font)
}

/// Lautheit (LUFS) von `song` mit `font`, ohne Ausgleich und ohne Clipper.
pub fn measure_song(song: &Song, font: &LoadedFont) -> Result<f64, String> {
    let mut meter = Meter::new(SAMPLE_RATE);
    offline::render(song, font, SAMPLE_RATE, Master::off(), |data| {
        meter.push(data)
    })?;
    meter
        .integrated()
        .ok_or_else(|| format!("{}: stumm", font.name))
}

/// Name, Größe und Änderungszeit der Datei (ohne sie zu lesen).
pub fn stamp(path: &Path) -> Option<FontStamp> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    Some(FontStamp {
        file: path.file_name()?.to_string_lossy().into_owned(),
        size: meta.len(),
        modified,
    })
}
