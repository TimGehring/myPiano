//! myPiano-Kern: Song, Theorie, Wiedergabe, Engine, Übungslogik und die Ports, über die die App
//! (Rune, cpal, midir, Dateien) angebunden ist. Siehe `docs/architecture-refactoring.md`.

#![forbid(unsafe_code)]
// Diese Lints prüfen nur öffentliche Bibliotheks-API. Der Kern ist API nur für die App im selben
// Workspace; in der Binary galten sie nicht, und der Umzug soll nichts am Code ändern.
#![allow(clippy::new_without_default, clippy::len_without_is_empty)]

pub mod bars;
pub mod engine;
pub mod input;
pub mod keys;
pub mod library;
pub mod midi_out;
pub mod playback;
pub mod ports;
pub mod practice;
pub mod song;
pub mod soundfonts;
pub mod theory;
pub mod timeline;
