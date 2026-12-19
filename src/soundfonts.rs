//! SoundFont-Ordner (Schritt 11a): auflisten, wählen, importieren, fehlende Instrumente zählen.
//! Rein bis auf Dateizugriffe; Laden und Abspielen bleibt in `audio`.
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
}

impl FontFile {
    /// Für Menü und Hinweise: ohne Endung.
    pub fn title(&self) -> &str {
        title_of(&self.name)
    }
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

/// Alle `*.sf2` im Ordner, nach Namen sortiert (ohne Groß-/Kleinschreibung). Fehlt der Ordner:
/// leer. SF3 kann rustysynth nicht lesen (ADR 0005), versteckte Dateien zählen nicht.
pub fn list(dir: &Path) -> Vec<FontFile> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<FontFile> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file() && is_soundfont(p))
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?.to_string();
            (!name.starts_with('.')).then_some(FontFile { name, path })
        })
        .collect();
    files.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.name.cmp(&b.name))
    });
    files
}

/// Die gewünschte SoundFont, wenn es sie gibt, sonst die erste.
pub fn pick<'a>(files: &'a [FontFile], wanted: Option<&str>) -> Option<&'a FontFile> {
    wanted
        .and_then(|w| files.iter().find(|f| f.name == w))
        .or_else(|| files.first())
}

/// Kopiert `src` in den Ordner (legt ihn an) und gibt den Zielpfad zurück. Liegt die Datei
/// schon dort, bleibt alles, wie es ist. Gibt es den Namen schon mit anderem Inhalt, wird
/// „Name 2.sf2“, „Name 3.sf2“, … daraus; mit gleichem Inhalt wird die vorhandene genommen.
/// Kopiert wird erst unter einem versteckten Namen und dann umbenannt: Ein abgebrochener
/// Import hinterlässt keine halbe SoundFont in der Liste.
pub fn import(src: &Path, dir: &Path) -> Result<PathBuf, String> {
    let name = src
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("{}: kein Dateiname", src.display()))?;
    if !is_soundfont(src) {
        return Err(format!("{name}: keine SF2-Datei"));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    if let (Ok(a), Ok(b)) = (src.canonicalize(), dir.canonicalize())
        && a.parent() == Some(b.as_path())
    {
        return Ok(a);
    }
    let stem = title_of(name);
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or(EXTENSION);
    for n in 1.. {
        let candidate = if n == 1 {
            dir.join(name)
        } else {
            dir.join(format!("{stem} {n}.{ext}"))
        };
        if candidate.exists() {
            if same_content(src, &candidate) {
                return Ok(candidate);
            }
            continue;
        }
        let file_name = candidate
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(name);
        let part = dir.join(format!(".{file_name}.part"));
        let copied = std::fs::copy(src, &part).and_then(|_| std::fs::rename(&part, &candidate));
        if let Err(e) = copied {
            let _ = std::fs::remove_file(&part);
            return Err(format!("{name}: {e}"));
        }
        return Ok(candidate);
    }
    unreachable!("1.. endet nie")
}

fn same_content(a: &Path, b: &Path) -> bool {
    let len = |p: &Path| std::fs::metadata(p).map(|m| m.len()).ok();
    if len(a).is_none() || len(a) != len(b) {
        return false;
    }
    match (std::fs::read(a), std::fs::read(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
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

/// Ordner im Finder zeigen (legt ihn vorher an). Startet `open`, wartet nicht.
pub fn reveal(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    std::process::Command::new("open")
        .arg(dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Finder: {e}"))
}

/// Winzige, gültige SF2-Dateien für Tests: ein kurzes Sample, ein Instrument, je ein Preset
/// pro (Bank, Programm). rustysynth liest sie wie eine echte SoundFont.
#[cfg(test)]
pub fn write_test_sf2(path: &Path, presets: &[(u16, u16)]) {
    fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = id.to_vec();
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(body);
        if body.len() % 2 == 1 {
            out.push(0);
        }
        out
    }
    fn list(kind: &[u8; 4], chunks: &[Vec<u8>]) -> Vec<u8> {
        let mut body = kind.to_vec();
        for c in chunks {
            body.extend(c);
        }
        chunk(b"LIST", &body)
    }
    fn name20(name: &str) -> Vec<u8> {
        let mut b = name.as_bytes().to_vec();
        b.resize(20, 0);
        b
    }
    let u16s = |v: &[u16]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();

    let info = list(
        b"INFO",
        &[
            chunk(b"ifil", &u16s(&[2, 1])),
            chunk(b"isng", b"EMU8000\0"),
            chunk(b"INAM", b"Test\0\0"),
        ],
    );
    // 100 Samples Sägezahn, dann 46 Nullen (wie die Spezifikation es verlangt).
    let mut samples: Vec<u8> = (0..100i16)
        .flat_map(|i| ((i - 50) * 200).to_le_bytes())
        .collect();
    samples.extend(std::iter::repeat_n(0u8, 46 * 2));
    let sdta = list(b"sdta", &[chunk(b"smpl", &samples)]);

    let mut phdr = Vec::new();
    let mut pbag = Vec::new();
    let mut pgen = Vec::new();
    for (i, &(bank, patch)) in presets.iter().enumerate() {
        phdr.extend(name20(&format!("P{bank}:{patch}")));
        phdr.extend(u16s(&[patch, bank, i as u16]));
        phdr.extend([0u8; 12]);
        pbag.extend(u16s(&[i as u16, 0]));
        pgen.extend(u16s(&[41, 0])); // instrument = 0
    }
    phdr.extend(name20("EOP"));
    phdr.extend(u16s(&[0, 0, presets.len() as u16]));
    phdr.extend([0u8; 12]);
    pbag.extend(u16s(&[presets.len() as u16, 0]));
    pgen.extend(u16s(&[0, 0]));

    let mut inst = name20("Saw");
    inst.extend(u16s(&[0]));
    inst.extend(name20("EOI"));
    inst.extend(u16s(&[1]));
    let ibag = u16s(&[0, 0, 1, 0]);
    let igen = u16s(&[53, 0, 0, 0]); // sampleID = 0, Ende

    let mut shdr = name20("Saw");
    for v in [0u32, 100, 10, 90, 44_100] {
        shdr.extend(v.to_le_bytes());
    }
    shdr.extend([60u8, 0]);
    shdr.extend(u16s(&[0, 1]));
    shdr.extend(name20("EOS"));
    shdr.extend([0u8; 26]);

    let pdta = list(
        b"pdta",
        &[
            chunk(b"phdr", &phdr),
            chunk(b"pbag", &pbag),
            chunk(b"pmod", &[0u8; 10]),
            chunk(b"pgen", &pgen),
            chunk(b"inst", &inst),
            chunk(b"ibag", &ibag),
            chunk(b"imod", &[0u8; 10]),
            chunk(b"igen", &igen),
            chunk(b"shdr", &shdr),
        ],
    );
    let mut body = b"sfbk".to_vec();
    body.extend(info);
    body.extend(sdta);
    body.extend(pdta);
    std::fs::write(path, chunk(b"RIFF", &body)).expect("Test-SoundFont schreiben");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::store::TempDir;

    fn voice(channel: u8, program: Option<u8>) -> Voice {
        let mut v = Voice::for_test(0, channel, 5);
        v.program = program;
        v
    }

    #[test]
    fn lists_only_sf2_files_sorted_by_name() {
        let dir = TempDir::new("sf-list");
        for name in ["b.sf2", "A.SF2", "c.sf3", "notes.txt", ".hidden.sf2"] {
            std::fs::write(dir.0.join(name), b"x").unwrap();
        }
        std::fs::create_dir(dir.0.join("ordner.sf2")).unwrap();
        let names: Vec<String> = list(&dir.0).into_iter().map(|f| f.name).collect();
        assert_eq!(names, ["A.SF2", "b.sf2"]);
        assert!(list(&dir.0.join("fehlt")).is_empty());
    }

    #[test]
    fn pick_prefers_the_wanted_font_and_falls_back_to_the_first() {
        let files = vec![
            FontFile {
                name: "a.sf2".into(),
                path: "/a.sf2".into(),
            },
            FontFile {
                name: "b.sf2".into(),
                path: "/b.sf2".into(),
            },
        ];
        assert_eq!(pick(&files, Some("b.sf2")).unwrap().name, "b.sf2");
        assert_eq!(pick(&files, Some("weg.sf2")).unwrap().name, "a.sf2");
        assert_eq!(pick(&files, None).unwrap().name, "a.sf2");
        assert!(pick(&[], Some("a.sf2")).is_none());
        assert_eq!(files[1].title(), "b");
    }

    #[test]
    fn import_copies_and_never_overwrites() {
        let src_dir = TempDir::new("sf-src");
        let dir = TempDir::new("sf-dest");
        let fonts = dir.0.join("soundfonts");
        let a = src_dir.0.join("Klavier.sf2");
        std::fs::write(&a, b"eins").unwrap();

        let first = import(&a, &fonts).unwrap();
        assert_eq!(first, fonts.join("Klavier.sf2"));
        assert_eq!(std::fs::read(&first).unwrap(), b"eins");
        assert_eq!(std::fs::read(&a).unwrap(), b"eins", "Quelle unverändert");
        // Gleiche Datei noch einmal: keine Kopie.
        assert_eq!(import(&a, &fonts).unwrap(), first);
        // Gleicher Name, anderer Inhalt: neuer Name, alte bleibt.
        std::fs::write(&a, b"zwei").unwrap();
        let second = import(&a, &fonts).unwrap();
        assert_eq!(second, fonts.join("Klavier 2.sf2"));
        assert_eq!(std::fs::read(&first).unwrap(), b"eins");
        // Liegt schon im Ordner: bleibt, wie sie ist.
        assert_eq!(
            import(&second, &fonts).unwrap(),
            second.canonicalize().unwrap()
        );
        assert_eq!(list(&fonts).len(), 2, "keine .part-Reste");
        assert!(import(&src_dir.0.join("x.sf3"), &fonts).is_err());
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

    #[test]
    fn test_soundfonts_load_in_rustysynth() {
        let dir = TempDir::new("sf-write");
        let path = dir.0.join("klein.sf2");
        write_test_sf2(&path, &[(0, 0), (0, 40), (128, 0)]);
        let font = crate::audio::load_soundfont(&path).unwrap();
        assert_eq!(font.presets(), vec![(0, 0), (0, 40), (128, 0)]);
    }
}
