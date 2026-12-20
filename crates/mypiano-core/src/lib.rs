//! myPiano-Kern: Song, Theorie, Wiedergabe, Engine, Übungslogik und die Ports, über die die App
//! (Rune, cpal, midir, Dateien) angebunden ist. Siehe `docs/architecture-refactoring.md`.

#![forbid(unsafe_code)]

pub mod aids;
pub mod bars;
pub mod engine;
pub mod hands;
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

/// Tests mit privaten MIDI-Dateien (urheberrechtlich geschützt, nicht im Repo, siehe
/// `.gitignore`): Fehlt `path` und ist `MYPIANO_SKIP_PRIVATE_MIDI=1` gesetzt (nur der
/// CI-Workflow), wird der Test übersprungen (Meldung auf stderr). Lokal ohne die Variable
/// scheitert er wie bisher, damit nichts stillschweigend ausfällt.
#[cfg(test)]
pub(crate) fn skip_private_midi(path: &str) -> bool {
    if std::path::Path::new(path).exists() {
        return false;
    }
    let skip = std::env::var_os("MYPIANO_SKIP_PRIVATE_MIDI").is_some_and(|v| v == "1");
    if skip {
        eprintln!("übersprungen: {path} fehlt (private MIDI-Datei, nicht im Repo)");
    }
    skip
}
