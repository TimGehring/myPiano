//! Adapter Dateisystem für den SoundFont-Ordner: auflisten (mit Anzeigename aus der Datei),
//! importieren (kopieren, nie überschreiben), im Finder zeigen.

use std::path::{Path, PathBuf};

use crate::soundfonts::*;

/// [`sf2_name`] für eine Datei, liest nur ihren Anfang.
pub fn read_name(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut head = Vec::with_capacity(4096);
    std::fs::File::open(path)
        .ok()?
        .take(INFO_LIMIT as u64)
        .read_to_end(&mut head)
        .ok()?;
    sf2_name(&head)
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
            (!name.starts_with('.')).then(|| FontFile::new(name, path.clone(), read_name(&path)))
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

/// Ordner im Dateimanager zeigen (legt ihn vorher an): macOS `open` (Finder), Windows
/// `explorer`, sonst `xdg-open`. Startet das Programm, wartet nicht.
pub fn reveal(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    std::process::Command::new(REVEAL_PROGRAM)
        .arg(dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("{}: {e}", crate::platform::FILE_MANAGER))
}

/// Programm für [`reveal`]. `explorer.exe` meldet auch bei Erfolg Exit-Code 1; darauf wartet
/// `reveal` ohnehin nicht.
const REVEAL_PROGRAM: &str = if cfg!(target_os = "macos") {
    "open"
} else if cfg!(target_os = "windows") {
    "explorer"
} else {
    "xdg-open"
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TempDir, write_test_sf2_named};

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

    /// Anzeigename aus `INAM`, ohne Metadaten der Dateiname ohne Endung.
    #[test]
    fn the_display_name_comes_from_the_metadata() {
        let dir = TempDir::new("sf-name");
        write_test_sf2_named(&dir.0.join("gu.sf2"), &[(0, 0)], "GeneralUser GS v1.471");
        write_test_sf2_named(&dir.0.join("leer.sf2"), &[(0, 0)], "  ");
        std::fs::write(dir.0.join("kaputt.sf2"), b"RIFF\x04\0\0\0sfbk").unwrap();
        let titles: Vec<(String, String)> = list(&dir.0)
            .into_iter()
            .map(|f| (f.name.clone(), f.title().to_owned()))
            .collect();
        assert_eq!(
            titles,
            [
                ("gu.sf2".into(), "GeneralUser GS v1.471".into()),
                ("kaputt.sf2".into(), "kaputt".into()),
                ("leer.sf2".into(), "leer".into()),
            ]
        );
        assert_eq!(sf2_name(b""), None);
        assert_eq!(
            sf2_name(b"RIFF\xff\xff\xff\xffsfbkLIST\xff\xff\xff\xff"),
            None
        );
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
}
