//! myPiano-Kern: Song, Theorie, Wiedergabe, Engine, Übungslogik und die Ports, über die die App
//! (Rune, cpal, midir, Dateien) angebunden ist. Siehe `docs/architecture-refactoring.md`.

#![forbid(unsafe_code)]

pub mod keys;
pub mod practice;
pub mod song;
pub mod theory;
