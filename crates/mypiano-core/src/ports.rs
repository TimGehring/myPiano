//! Ports: die Schnittstellen, über die der Kern mit der Außenwelt spricht, ohne sie zu kennen
//! (siehe `docs/architecture-refactoring.md`, 2.2). Die Adapter dazu liegen in der App
//! (`src/adapters/`), die Test-Ersätze neben den Typen (`VirtualClock`, `FakePort`,
//! `FakeKeyboard`, Temp-Store).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::input::{InputFeed, StatusSlot};
use crate::library::Library;

/// „Jetzt“ auf der Uhr des Audio-Streams (Adapter: cpal `Stream::now()`).
pub use crate::engine::StreamNow as TimeSource;
/// Bytes an ein MIDI-Gerät (Adapter: `MidirPort`).
pub use crate::midi_out::MidiPort;
/// Wiedergabe steuern und Position lesen (UI → Kern).
pub use crate::playback::Clock;
/// Klangerzeuger im Audio-Thread: MIDI-Events rein, Samples raus (Adapter: `RustySynth`).
pub use crate::playback::Synth;

/// UI wecken (View neu bauen). Genau der Typ von `rune::Waker`.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// Warum die Bibliothek nicht gelesen wurde.
#[derive(Debug, Clone, PartialEq)]
pub enum LibraryProblem {
    /// Systemfehler beim Lesen.
    Unreadable(String),
    /// Kein JSON oder ohne Schema (mit Grund).
    Corrupt(String),
    /// Von einer neueren Version (Schema).
    TooNew(u64),
}

/// Hinweis für die UI, wenn die Bibliothek nicht gelesen wurde: Grund und ob die Datei
/// gesichert wurde (Name der Sicherung bzw. Systemfehler). Den Text baut die App.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryNotice {
    pub problem: LibraryProblem,
    pub backup: Result<String, String>,
}

/// Ergebnis von [`LibraryStore::load`].
#[derive(Debug)]
pub struct Loaded {
    pub library: Library,
    /// Datei kaputt, zu neu oder unlesbar.
    pub notice: Option<LibraryNotice>,
    /// `false`, wenn eine unlesbare Datei nicht gesichert werden konnte: dann wird sie auch
    /// nicht überschrieben.
    pub writable: bool,
}

/// Bibliothek laden und speichern (Adapter: `library_file::Store`, JSON-Datei, atomar).
pub trait LibraryStore {
    fn load(&self) -> Loaded;
    fn save(&self, library: &Library) -> io::Result<()>;
    /// Ordner der Bibliothek (daneben liegt `soundfonts/`).
    fn dir(&self) -> &Path;
    /// Die Datei, für Meldungen.
    fn file(&self) -> PathBuf;
}

/// MIDI-Eingänge finden, verbinden und die Töne in den [`InputFeed`] schreiben, den
/// Gerätestand in den [`StatusSlot`] (Adapter: `midir_in::MidirWatcher`). `wake` nach jeder
/// Änderung des Gerätestands. `Err`, wenn das MIDI-System nicht startet (dann später erneut).
pub trait KeyboardWatcher {
    fn spawn(&mut self, feed: InputFeed, slot: Arc<StatusSlot>, wake: Wake) -> Result<(), String>;
}
