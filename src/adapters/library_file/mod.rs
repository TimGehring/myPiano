//! `library.json` lesen und schreiben. Schreiben ist atomar (temp-Datei im selben Ordner,
//! `sync_all`, `rename`). Eine kaputte oder zu neue Datei wird als `library.json.bak` gesichert;
//! dann geht es mit leerer Bibliothek weiter, nie mit einem Panic.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::library::Library;
pub use crate::ports::Loaded;
use crate::ports::{LibraryNotice, LibraryProblem, LibraryStore};

mod json;

pub use json::{LoadError, from_json, song_key, to_json};

pub const FILE: &str = "library.json";
/// Umgebungsvariable für einen anderen Ordner der Bibliothek (Prüfläufe).
pub const LIBRARY_DIR_ENV: &str = "MYPIANO_LIBRARY_DIR";
pub const BACKUP: &str = "library.json.bak";
/// Ordner für die Sicherungen beim Start (neben `library.json`).
pub const BACKUPS_DIR: &str = "library.backups";
/// So viele Sicherungen bleiben (die ältesten fallen weg).
pub const BACKUPS_KEPT: usize = 5;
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
    /// die echte Bibliothek), sonst der Datenordner des Systems ([`app_data_dir`]):
    /// macOS `~/Library/Application Support/myPiano/`, Windows `%APPDATA%\myPiano\`. `None`,
    /// wenn die Umgebung keinen hergibt. **Nur `main` ruft das auf** und reicht den Store hinein;
    /// Tests bauen immer einen eigenen (`test_support::TempDir`). Das prüft der Test
    /// `library_location_is_only_decided_in_main`.
    pub fn default_location() -> Option<Store> {
        Store::location_from(std::env::var_os(LIBRARY_DIR_ENV), app_data_dir())
    }

    /// Ordner aus `MYPIANO_LIBRARY_DIR` (nicht leer), sonst `data_dir`.
    fn location_from(dir: Option<std::ffi::OsString>, data_dir: Option<PathBuf>) -> Option<Store> {
        if let Some(dir) = dir.filter(|d| !d.is_empty()) {
            return Some(Store::new(dir));
        }
        data_dir.map(Store::new)
    }

    pub fn file(&self) -> PathBuf {
        self.dir.join(FILE)
    }

    pub fn backup(&self) -> PathBuf {
        self.dir.join(BACKUP)
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.dir.join(BACKUPS_DIR)
    }

    /// Sicherung beim Start: `library.json` nach `library.backups/library-<UTC-Zeit>.json`
    /// kopieren, nur die letzten [`BACKUPS_KEPT`] behalten. Ohne Datei nichts. Gibt den Pfad
    /// der neuen Sicherung zurück. `now` = Unix-Sekunden.
    pub fn back_up(&self, now: u64) -> io::Result<Option<PathBuf>> {
        if !self.file().is_file() {
            return Ok(None);
        }
        let dir = self.backups_dir();
        fs::create_dir_all(&dir)?;
        let dest = dir.join(format!("library-{}.json", stamp(now)));
        fs::copy(self.file(), &dest)?;
        // Namen sortieren wie die Zeit (`library-JJJJ-MM-TT-hhmmss.json`).
        let mut backups: Vec<PathBuf> = fs::read_dir(&dir)?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("library-") && n.ends_with(".json"))
            })
            .collect();
        backups.sort();
        let excess = backups.len().saturating_sub(BACKUPS_KEPT);
        for old in &backups[..excess] {
            fs::remove_file(old)?;
        }
        Ok(Some(dest))
    }

    /// Liest die Bibliothek. Vorher (beim Start, bevor zum ersten Mal geschrieben wird) eine
    /// Sicherung ([`Self::back_up`]); scheitert sie, geht es mit einer Meldung auf stderr weiter.
    /// Fehlt die Datei: leer, ohne Hinweis. Ist sie unlesbar, kaputt oder zu neu: sichern, leer
    /// weiter, Hinweis.
    pub fn load(&self) -> Loaded {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        if let Err(e) = self.back_up(now) {
            eprintln!("Bibliothek: Sicherung nach {BACKUPS_DIR} gescheitert: {e}");
        }
        let why = match fs::read_to_string(self.file()) {
            Ok(text) => match from_json(&text) {
                Ok(library) => {
                    return Loaded {
                        library,
                        notice: None,
                        writable: true,
                    };
                }
                Err(LoadError::Corrupt(why)) => LibraryProblem::Corrupt(why),
                Err(LoadError::TooNew(schema)) => LibraryProblem::TooNew(schema),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Loaded {
                    library: Library::default(),
                    notice: None,
                    writable: true,
                };
            }
            Err(e) => LibraryProblem::Unreadable(e.to_string()),
        };
        eprintln!("Bibliothek {}: {why:?}", self.file().display());
        let backup = fs::rename(self.file(), self.backup())
            .map(|()| BACKUP.to_string())
            .map_err(|e| e.to_string());
        let writable = backup.is_ok();
        Loaded {
            library: Library::default(),
            notice: Some(LibraryNotice {
                problem: why,
                backup,
            }),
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

/// Unix-Sekunden als `JJJJ-MM-TT-hhmmss` (UTC), sortierbar wie die Zeit.
pub fn stamp(unix: u64) -> String {
    let days = (unix / 86_400) as i64;
    let secs = unix % 86_400;
    // Tage seit 1970-01-01 → Datum (Howard Hinnant, „civil_from_days“).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}-{:02}{:02}{:02}",
        secs / 3_600,
        secs / 60 % 60,
        secs % 60
    )
}

/// Ordner von myPiano im Datenordner des Systems (Schritt 19, [[windows-port]]): macOS aus
/// `HOME`, Windows aus `APPDATA` (Roaming), sonst `XDG_DATA_HOME` bzw. `~/.local/share`.
/// iOS/iPadOS (Schritt 20, [[ipad-port]]): wie macOS, `HOME` ist dort der Container der App
/// (Sandbox), `Library/Application Support` darin ist privat und wird gesichert.
#[cfg(any(target_os = "macos", target_os = "ios"))]
fn app_data_dir() -> Option<PathBuf> {
    mac_data_dir(std::env::var_os("HOME"))
}

#[cfg(target_os = "windows")]
fn app_data_dir() -> Option<PathBuf> {
    windows_data_dir(std::env::var_os("APPDATA"))
}

#[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows")))]
fn app_data_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            non_empty(std::env::var_os("HOME")).map(|h| Path::new(&h).join(".local/share"))
        })?;
    Some(base.join(APP_DIR))
}

/// Name des Ordners im Datenordner.
const APP_DIR: &str = "myPiano";

#[cfg_attr(
    not(any(test, not(any(target_os = "macos", target_os = "ios")))),
    allow(dead_code)
)]
fn non_empty(v: Option<std::ffi::OsString>) -> Option<std::ffi::OsString> {
    v.filter(|v| !v.is_empty())
}

/// macOS: `$HOME/Library/Application Support/myPiano` (wie vor Schritt 19, ohne Filter für
/// ein leeres `HOME`).
#[cfg_attr(
    not(any(test, target_os = "macos", target_os = "ios")),
    allow(dead_code)
)]
fn mac_data_dir(home: Option<std::ffi::OsString>) -> Option<PathBuf> {
    let home = home?;
    Some(
        Path::new(&home)
            .join("Library/Application Support")
            .join(APP_DIR),
    )
}

/// Windows: `%APPDATA%\myPiano` (Roaming, wie die meisten Desktop-Apps; `LOCALAPPDATA` wäre
/// pro Rechner, die Bibliothek soll aber mit dem Profil wandern).
#[cfg_attr(not(any(test, target_os = "windows")), allow(dead_code))]
fn windows_data_dir(appdata: Option<std::ffi::OsString>) -> Option<PathBuf> {
    let appdata = non_empty(appdata)?;
    Some(Path::new(&appdata).join(APP_DIR))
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

    #[test]
    fn stamps_are_utc_dates() {
        assert_eq!(stamp(0), "1970-01-01-000000");
        assert_eq!(stamp(951_782_400), "2000-02-29-000000");
        assert_eq!(stamp(1_797_690_396), "2026-12-19-142636");
    }

    /// Beim Start (Laden) wird die Datei gesichert, bevor irgendetwas geschrieben wird; es
    /// bleiben die letzten fünf.
    #[test]
    fn loading_backs_up_the_library_and_keeps_the_last_five() {
        let dir = TempDir::new("backups");
        let store = Store::new(&dir.0);
        assert_eq!(
            store.back_up(1_000).unwrap(),
            None,
            "ohne Datei keine Sicherung"
        );
        store.save(&sample()).unwrap();
        let original = fs::read_to_string(store.file()).unwrap();
        for i in 0..7u64 {
            store.back_up(1_767_225_600 + i * 86_400).unwrap(); // ab 2026-01-01
        }
        let mut names: Vec<String> = fs::read_dir(store.backups_dir())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "library-2026-01-03-000000.json",
                "library-2026-01-04-000000.json",
                "library-2026-01-05-000000.json",
                "library-2026-01-06-000000.json",
                "library-2026-01-07-000000.json",
            ]
        );
        // `load` legt selbst eine an, mit dem Inhalt von vor dem ersten Schreiben.
        let before = names.len();
        let loaded = store.load();
        assert_eq!(loaded.library, sample());
        let newest = fs::read_dir(store.backups_dir())
            .unwrap()
            .map(|e| e.unwrap().path())
            .max()
            .unwrap();
        assert_eq!(fs::read_to_string(&newest).unwrap(), original);
        assert_eq!(before, BACKUPS_KEPT);
        assert_eq!(
            fs::read_dir(store.backups_dir()).unwrap().count(),
            BACKUPS_KEPT
        );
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
        let data = mac_data_dir(Some("/Users/x".into()));
        assert_eq!(
            Store::location_from(Some("/tmp/pruef".into()), data.clone()),
            Some(Store::new("/tmp/pruef"))
        );
        let default = Some(Store::new("/Users/x/Library/Application Support/myPiano"));
        assert_eq!(Store::location_from(Some("".into()), data.clone()), default);
        assert_eq!(Store::location_from(None, data), default);
        assert_eq!(Store::location_from(None, None), None);
    }

    /// Schritt 19: macOS unverändert, Windows `%APPDATA%\myPiano`; ein leeres `APPDATA`
    /// zählt nicht.
    #[test]
    fn the_data_dir_follows_the_platform() {
        assert_eq!(
            mac_data_dir(Some("/Users/x".into())),
            Some(PathBuf::from(
                "/Users/x/Library/Application Support/myPiano"
            ))
        );
        assert_eq!(mac_data_dir(None), None);
        let appdata = r"C:\Users\x\AppData\Roaming";
        assert_eq!(
            windows_data_dir(Some(appdata.into())),
            Some(Path::new(appdata).join("myPiano"))
        );
        assert_eq!(windows_data_dir(Some("".into())), None);
        assert_eq!(windows_data_dir(None), None);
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
        let mut names: Vec<_> = fs::read_dir(dir.0.join("neu/myPiano"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        // Neben der Datei nur die Sicherung vom Laden, keine Temp-Datei.
        assert_eq!(names, vec![BACKUPS_DIR.to_string(), FILE.to_string()]);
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
        let notice = (crate::i18n::DE.errors.library)(&loaded.notice.unwrap());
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
        let notice = (crate::i18n::DE.errors.library)(&loaded.notice.unwrap());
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
