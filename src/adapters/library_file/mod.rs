//! `library.json` lesen und schreiben. Schreiben ist atomar (temp-Datei im selben Ordner,
//! `sync_all`, `rename`). Eine kaputte oder zu neue Datei wird als `library.json.bak` gesichert;
//! dann geht es mit leerer Bibliothek weiter, nie mit einem Panic.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::library::Library;
use crate::ports::LibraryStore;
pub use crate::ports::Loaded;

mod json;

pub use json::{from_json, song_key, to_json};

pub const FILE: &str = "library.json";
/// Umgebungsvariable für einen anderen Ordner der Bibliothek (Prüfläufe).
pub const LIBRARY_DIR_ENV: &str = "MYPIANO_LIBRARY_DIR";
pub const BACKUP: &str = "library.json.bak";
const TEMP: &str = "library.json.tmp";

/// Ordner der Bibliothek.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store {
    dir: PathBuf,
}

/// Der Adapter: [`LibraryStore`] über die Methoden oben.
impl LibraryStore for Store {
    fn load(&self) -> Loaded {
        Store::load(self)
    }

    fn save(&self, library: &Library) -> io::Result<()> {
        Store::save(self, library)
    }

    fn dir(&self) -> &Path {
        Store::dir(self)
    }

    fn file(&self) -> PathBuf {
        Store::file(self)
    }
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Store {
        Store { dir: dir.into() }
    }

    /// Ordner der Bibliothek (daneben liegt `soundfonts/`).
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// `$MYPIANO_LIBRARY_DIR`, wenn gesetzt (Prüfläufe im Fenster und im Bundle, nie gegen
    /// die echte Bibliothek), sonst `~/Library/Application Support/myPiano/`, `None` ohne
    /// `HOME`. **Nur `main` ruft das auf** und reicht den Store hinein; Tests bauen immer einen
    /// eigenen (`test_support::TempDir`). Das prüft der Test
    /// `library_location_is_only_decided_in_main`.
    pub fn default_location() -> Option<Store> {
        Store::location_from(std::env::var_os(LIBRARY_DIR_ENV), std::env::var_os("HOME"))
    }

    /// Ordner aus `MYPIANO_LIBRARY_DIR` (nicht leer), sonst aus `HOME`.
    fn location_from(
        dir: Option<std::ffi::OsString>,
        home: Option<std::ffi::OsString>,
    ) -> Option<Store> {
        if let Some(dir) = dir.filter(|d| !d.is_empty()) {
            return Some(Store::new(dir));
        }
        let home = home?;
        Some(Store::new(
            Path::new(&home).join("Library/Application Support/myPiano"),
        ))
    }

    pub fn file(&self) -> PathBuf {
        self.dir.join(FILE)
    }

    pub fn backup(&self) -> PathBuf {
        self.dir.join(BACKUP)
    }

    /// Liest die Bibliothek. Fehlt die Datei: leer, ohne Hinweis. Ist sie unlesbar, kaputt oder
    /// zu neu: sichern, leer weiter, Hinweis.
    pub fn load(&self) -> Loaded {
        let why = match fs::read_to_string(self.file()) {
            Ok(text) => match from_json(&text) {
                Ok(library) => {
                    return Loaded {
                        library,
                        notice: None,
                        writable: true,
                    };
                }
                Err(e) => e.to_string(),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Loaded {
                    library: Library::default(),
                    notice: None,
                    writable: true,
                };
            }
            Err(e) => format!("nicht lesbar ({e})"),
        };
        eprintln!("Bibliothek {}: {why}", self.file().display());
        let (notice, writable) = match fs::rename(self.file(), self.backup()) {
            Ok(()) => (
                format!("Bibliothek {why}: als {BACKUP} gesichert, Einstellungen beginnen neu."),
                true,
            ),
            Err(e) => (
                format!(
                    "Bibliothek {why} und nicht gesichert ({e}): Einstellungen werden nicht \
                     gespeichert."
                ),
                false,
            ),
        };
        Loaded {
            library: Library::default(),
            notice: Some(notice),
            writable,
        }
    }

    /// Schreibt atomar: erst `library.json.tmp`, dann `rename` über `library.json`. Scheitert
    /// etwas, bleibt die alte Datei, wie sie war.
    pub fn save(&self, library: &Library) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let temp = self.dir.join(TEMP);
        let written = (|| {
            let mut f = fs::File::create(&temp)?;
            f.write_all(to_json(library).as_bytes())?;
            f.write_all(b"\n")?;
            f.sync_all()?;
            fs::rename(&temp, self.file())
        })();
        if written.is_err() {
            let _ = fs::remove_file(&temp);
        }
        written
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{Library, SongKey};
    use crate::test_support::TempDir;

    fn sample() -> Library {
        let mut lib = Library::default();
        lib.open(
            &SongKey("aa".into()),
            Path::new("/x/a.mid"),
            "a",
            12.0,
            1_000,
        );
        lib.globals.note_names = false;
        lib
    }

    /// Schutz der echten `library.json` (siehe CLAUDE.md): Der Speicherort wird nur in `main`
    /// bestimmt. Kein anderer Code, insbesondere kein Test und kein Startzustand, ruft
    /// `default_location` auf; Tests bekommen immer einen Temp-Store.
    #[test]
    fn library_location_is_only_decided_in_main() {
        let needle = ["default", "_location("].concat();
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut calls = Vec::new();
        let mut stack = vec![src.clone()];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = fs::read_to_string(&path).unwrap();
                    for (i, line) in text.lines().enumerate() {
                        if line.contains(&needle) && !line.contains(&["fn ", &needle].concat()) {
                            calls.push((
                                path.strip_prefix(&src).unwrap().to_owned(),
                                i,
                                text.clone(),
                            ));
                        }
                    }
                }
            }
        }
        assert_eq!(
            calls.len(),
            1,
            "genau ein Aufruf erwartet: {:?}",
            calls.iter().map(|c| (&c.0, c.1 + 1)).collect::<Vec<_>>()
        );
        let (file, line, text) = &calls[0];
        assert_eq!(file, Path::new("main.rs"));
        let main_start = text
            .lines()
            .position(|l| l.starts_with("fn main()"))
            .unwrap();
        let main_end = main_start
            + text
                .lines()
                .skip(main_start)
                .position(|l| l == "}")
                .unwrap();
        assert!(
            (main_start..main_end).contains(line),
            "Aufruf muss in `fn main` stehen (Zeile {})",
            line + 1
        );
    }

    #[test]
    fn the_library_dir_can_be_overridden() {
        let home = Some("/Users/x".into());
        assert_eq!(
            Store::location_from(Some("/tmp/pruef".into()), home.clone()),
            Some(Store::new("/tmp/pruef"))
        );
        let default = Some(Store::new("/Users/x/Library/Application Support/myPiano"));
        assert_eq!(Store::location_from(Some("".into()), home.clone()), default);
        assert_eq!(Store::location_from(None, home), default);
        assert_eq!(Store::location_from(None, None), None);
    }

    #[test]
    fn a_missing_file_is_an_empty_library_without_notice() {
        let dir = TempDir::new("missing");
        let loaded = dir.store().load();
        assert_eq!(loaded.library, Library::default());
        assert!(loaded.notice.is_none());
        assert!(loaded.writable);
    }

    #[test]
    fn save_then_load_round_trips_and_leaves_no_temp_file() {
        let dir = TempDir::new("roundtrip");
        let store = Store::new(dir.0.join("neu/myPiano")); // Ordner wird angelegt
        store.save(&sample()).unwrap();
        assert_eq!(store.load().library, sample());
        let names: Vec<_> = fs::read_dir(dir.0.join("neu/myPiano"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, vec![FILE.to_string()]);
    }

    /// Scheitert das Schreiben (Ordner schreibgeschützt), bleibt die alte Datei unverändert:
    /// Es wird nie in `library.json` selbst geschrieben.
    #[cfg(unix)]
    #[test]
    fn a_failed_save_keeps_the_old_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TempDir::new("readonly");
        let store = dir.store();
        store.save(&sample()).unwrap();
        let before = fs::read(store.file()).unwrap();
        fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o555)).unwrap();
        let mut changed = sample();
        changed.globals.note_names = true;
        let result = store.save(&changed);
        fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(result.is_err());
        assert_eq!(fs::read(store.file()).unwrap(), before);
        assert!(!dir.0.join(TEMP).exists());
    }

    /// Eine liegen gebliebene temp-Datei (Absturz beim Schreiben) stört weder Laden noch
    /// Speichern.
    #[test]
    fn a_stale_temp_file_is_ignored_and_replaced() {
        let dir = TempDir::new("stale");
        let store = dir.store();
        store.save(&sample()).unwrap();
        fs::write(dir.0.join(TEMP), "{ halb geschrieben").unwrap();
        assert_eq!(store.load().library, sample());
        store.save(&Library::default()).unwrap();
        assert_eq!(store.load().library, Library::default());
        assert!(!dir.0.join(TEMP).exists());
    }

    #[test]
    fn a_broken_file_is_backed_up_and_the_app_starts_empty() {
        let dir = TempDir::new("broken");
        let store = dir.store();
        fs::write(store.file(), "{ kaputt").unwrap();
        let loaded = store.load();
        assert_eq!(loaded.library, Library::default());
        assert!(loaded.writable);
        let notice = loaded.notice.unwrap();
        assert!(notice.contains("beschädigt"), "{notice}");
        assert!(notice.contains(BACKUP), "{notice}");
        assert_eq!(fs::read_to_string(store.backup()).unwrap(), "{ kaputt");
        assert!(!store.file().exists());
        // Danach wird normal gespeichert, die Sicherung bleibt.
        store.save(&sample()).unwrap();
        assert_eq!(store.load().library, sample());
        assert_eq!(fs::read_to_string(store.backup()).unwrap(), "{ kaputt");
    }

    #[test]
    fn a_file_from_a_newer_version_is_backed_up_not_overwritten() {
        let dir = TempDir::new("newer");
        let store = dir.store();
        let newer = "{\"schema\": 2, \"songs\": [], \"zukunft\": true}";
        fs::write(store.file(), newer).unwrap();
        let loaded = store.load();
        assert_eq!(loaded.library, Library::default());
        let notice = loaded.notice.unwrap();
        assert!(notice.contains("neueren"), "{notice}");
        assert_eq!(fs::read_to_string(store.backup()).unwrap(), newer);
    }

    #[test]
    fn invalid_utf8_counts_as_broken() {
        let dir = TempDir::new("utf8");
        let store = dir.store();
        fs::write(store.file(), [0xff, 0xfe, 0x00]).unwrap();
        let loaded = store.load();
        assert!(loaded.notice.is_some());
        assert!(store.backup().exists());
    }
}
