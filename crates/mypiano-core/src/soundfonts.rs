//! SoundFonts (Schritt 11a): wählen, Anzeigename aus den Metadaten, fehlende Instrumente zählen.
//! Rein; Dateizugriffe (auflisten, importieren, im Finder zeigen) stehen in
//! `adapters::soundfont_dir`, Laden und Abspielen in `adapters::soundfont_synth`.
//!
//! Der Ordner liegt neben der Bibliothek: `~/Library/Application Support/myPiano/soundfonts`,
//! mit `MYPIANO_LIBRARY_DIR` dessen `soundfonts` (Prüfläufe, Tests mit eigenem Ordner).
//! Gewählt wird per Dateiname (global, optional pro Song, siehe `library`).

use std::path::{Path, PathBuf};

use crate::song::{Voice, gm};

pub const EXTENSION: &str = "sf2";

pub const EXTENSIONS: [&str; 1] = [EXTENSION];

/// Eine SoundFont im Ordner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontFile {
    /// Dateiname (Schlüssel der Wahl), z. B. `GeneralUser-GS.sf2`.
    pub name: String,
    pub path: PathBuf,
    /// Anzeigename: der Name aus der SoundFont (`INAM`), sonst der Dateiname ohne Endung.
    pub display: String,
}

impl FontFile {
    /// `display`: Name aus der SoundFont (`INAM`, siehe [`sf2_name`]), sonst der Dateiname ohne
    /// Endung.
    pub fn new(name: String, path: PathBuf, display: Option<String>) -> FontFile {
        let display = display.unwrap_or_else(|| title_of(&name).to_owned());
        FontFile {
            name,
            path,
            display,
        }
    }

    /// Für Menü und Hinweise.
    pub fn title(&self) -> &str {
        &self.display
    }
}

/// Höchstens so viele Bytes liest `adapters::soundfont_dir::read_name` (der `INFO`-Block steht am Anfang und ist klein).
pub const INFO_LIMIT: usize = 64 * 1024;

/// Name der SoundFont aus ihren Metadaten: `RIFF … sfbk`, dann `LIST … INFO` mit dem Teil
/// `INAM` (nullterminierter Text). `None`, wenn es ihn nicht gibt oder er leer ist.
pub fn sf2_name(bytes: &[u8]) -> Option<String> {
    let u32_at = |i: usize| -> Option<usize> {
        Some(u32::from_le_bytes(bytes.get(i..i + 4)?.try_into().ok()?) as usize)
    };
    if bytes.get(0..4)? != b"RIFF" || bytes.get(8..12)? != b"sfbk" {
        return None;
    }
    // Erste Liste nach dem Kopf (in jeder SF2 der INFO-Block).
    let mut i = 12;
    while i + 12 <= bytes.len() {
        let size = u32_at(i + 4)?;
        if bytes.get(i..i + 4)? == b"LIST" && bytes.get(i + 8..i + 12)? == b"INFO" {
            let end = (i + 8 + size).min(bytes.len());
            let mut j = i + 12;
            while j + 8 <= end {
                let len = u32_at(j + 4)?;
                if bytes.get(j..j + 4)? == b"INAM" {
                    let raw = bytes.get(j + 8..(j + 8 + len).min(end))?;
                    let raw = raw.split(|&b| b == 0).next().unwrap_or(raw);
                    let name = String::from_utf8_lossy(raw).trim().to_owned();
                    return (!name.is_empty()).then_some(name);
                }
                j += 8 + len + (len & 1);
            }
            return None;
        }
        i += 8 + size + (size & 1);
    }
    None
}

pub fn title_of(name: &str) -> &str {
    Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name)
}

pub fn is_soundfont(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(EXTENSION))
}

/// Die gewünschte SoundFont, wenn es sie gibt, sonst die erste.
pub fn pick<'a>(files: &'a [FontFile], wanted: Option<&str>) -> Option<&'a FontFile> {
    wanted
        .and_then(|w| files.iter().find(|f| f.name == w))
        .or_else(|| files.first())
}

/// Instrumente des Songs, die die SoundFont nicht hat (Namen, ohne Doppelte). `presets` sind
/// (Bank, Programm) der SoundFont. So wie rustysynth sucht: Melodie-Kanäle in Bank 0 (ohne
/// Program Change Programm 0), Schlagzeug (Kanal 10) in Bank 128, notfalls Kit 128:0. Was
/// fehlt, spielt rustysynth mit dem Preset mit der kleinsten Nummer (in GM-SoundFonts
/// Programm 0, Klavier).
pub fn missing_instruments(voices: &[Voice], presets: &[(i32, i32)]) -> Vec<String> {
    let has = |bank: i32, patch: i32| presets.contains(&(bank, patch));
    let mut missing: Vec<String> = Vec::new();
    for v in voices.iter().filter(|v| v.note_count > 0) {
        let program = i32::from(v.program.unwrap_or(0));
        let name = if v.is_drums() {
            if has(128, program) || has(128, 0) {
                continue;
            }
            "Schlagzeug".to_string()
        } else {
            if has(0, program) {
                continue;
            }
            gm::instrument_name(program as u8).to_string()
        };
        if !missing.contains(&name) {
            missing.push(name);
        }
    }
    missing
}

/// Kurzer Hinweis zu fehlenden Instrumenten, `None` wenn alle da sind.
pub fn missing_notice(missing: &[String]) -> Option<String> {
    match missing.len() {
        0 => None,
        1 => Some("1 Instrument fehlt in dieser SoundFont".into()),
        n => Some(format!("{n} Instrumente fehlen in dieser SoundFont")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voice(channel: u8, program: Option<u8>) -> Voice {
        let mut v = Voice::for_test(0, channel, 5);
        v.program = program;
        v
    }

    #[test]
    fn pick_prefers_the_wanted_font_and_falls_back_to_the_first() {
        let files = vec![
            FontFile::new("a.sf2".into(), "/a.sf2".into(), None),
            FontFile::new("b.sf2".into(), "/b.sf2".into(), None),
        ];
        assert_eq!(pick(&files, Some("b.sf2")).unwrap().name, "b.sf2");
        assert_eq!(pick(&files, Some("weg.sf2")).unwrap().name, "a.sf2");
        assert_eq!(pick(&files, None).unwrap().name, "a.sf2");
        assert!(pick(&[], Some("a.sf2")).is_none());
        assert_eq!(files[1].title(), "b");
    }

    #[test]
    fn counts_missing_instruments_like_rustysynth_falls_back() {
        let voices = [
            voice(0, Some(0)),  // Flügel
            voice(1, Some(40)), // Violine
            voice(2, Some(40)), // noch eine Violine: einmal zählen
            voice(3, None),     // ohne Program Change: Programm 0
            voice(9, Some(25)), // Schlagzeug, Kit 25
        ];
        let piano_only = [(0, 0)];
        assert_eq!(
            missing_instruments(&voices, &piano_only),
            ["Violine", "Schlagzeug"]
        );
        let gm = [(0, 0), (0, 40), (128, 0)];
        assert!(
            missing_instruments(&voices, &gm).is_empty(),
            "Kit 25 → 128:0"
        );
        assert_eq!(
            missing_notice(&missing_instruments(&voices, &piano_only)).as_deref(),
            Some("2 Instrumente fehlen in dieser SoundFont")
        );
        assert_eq!(
            missing_notice(&["Violine".into()]).as_deref(),
            Some("1 Instrument fehlt in dieser SoundFont")
        );
        assert_eq!(missing_notice(&[]), None);
        // Stimmen ohne Noten zählen nicht.
        let mut silent = voice(1, Some(40));
        silent.note_count = 0;
        assert!(missing_instruments(&[silent], &piano_only).is_empty());
    }
}
