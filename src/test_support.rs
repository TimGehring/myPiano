//! Helfer nur für Tests: eigenes temp-Verzeichnis (nie die echte Bibliothek), Mini-SoundFonts.

use std::fs;
use std::path::{Path, PathBuf};

use crate::adapters::library_file::Store;

/// Eigener, leerer Ordner unter dem System-temp für Tests; wird beim Fallenlassen gelöscht.
pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new(name: &str) -> TempDir {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("mypiano-test-{}-{name}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    pub fn store(&self) -> Store {
        Store::new(&self.0)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Winzige, gültige SF2-Dateien für Tests: ein kurzes Sample, ein Instrument, je ein Preset
/// pro (Bank, Programm). rustysynth liest sie wie eine echte SoundFont.
pub fn write_test_sf2(path: &Path, presets: &[(u16, u16)]) {
    let stem = path
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    write_test_sf2_named(path, presets, &stem);
}

/// Wie [`write_test_sf2`], mit eigenem Namen in den Metadaten (`INAM`).
pub fn write_test_sf2_named(path: &Path, presets: &[(u16, u16)], inam: &str) {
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
            chunk(b"INAM", &{
                // Nullterminiert und gerade lang (rustysynth überspringt kein Füllbyte).
                let mut n = inam.as_bytes().to_vec();
                n.push(0);
                if n.len() % 2 == 1 {
                    n.push(0);
                }
                n
            }),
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

mod tests {
    use super::*;

    #[test]
    fn test_soundfonts_load_in_rustysynth() {
        let dir = TempDir::new("sf-write");
        let path = dir.0.join("klein.sf2");
        write_test_sf2(&path, &[(0, 0), (0, 40), (128, 0)]);
        let font = crate::adapters::soundfont_synth::load_soundfont(&path).unwrap();
        assert_eq!(font.presets(), vec![(0, 0), (0, 40), (128, 0)]);
    }
}

/// Tests mit privaten MIDI-Dateien (urheberrechtlich geschützt, nicht im Repo, siehe
/// `.gitignore`): Fehlt `path` und ist `MYPIANO_SKIP_PRIVATE_MIDI=1` gesetzt (nur der
/// CI-Workflow), wird der Test übersprungen (Meldung auf stderr). Lokal ohne die Variable
/// scheitert er wie bisher, damit nichts stillschweigend ausfällt.
pub fn skip_private_midi(path: &str) -> bool {
    if std::path::Path::new(path).exists() {
        return false;
    }
    let skip = std::env::var_os("MYPIANO_SKIP_PRIVATE_MIDI").is_some_and(|v| v == "1");
    if skip {
        eprintln!("übersprungen: {path} fehlt (private MIDI-Datei, nicht im Repo)");
    }
    skip
}
