//! myPiano-Kern: Song, Theorie, Wiedergabe, Engine, Übungslogik und die Ports, über die die App
//! (Rune, cpal, midir, Dateien) angebunden ist. Siehe `docs/architecture-refactoring.md`.

#![forbid(unsafe_code)]

pub mod aids;
pub mod bars;
pub mod engine;
pub mod hands;
pub mod input;
pub mod keys;
pub mod lang;
pub mod library;
pub mod loudness;
pub mod midi_out;
pub mod playback;
pub mod ports;
pub mod practice;
pub mod song;
pub mod soundfonts;
pub mod theory;
pub mod timeline;
