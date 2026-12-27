//! Fehler und Hinweise aus Geräten und Dateien, soweit sie in der Oberfläche stehen. Meldungen
//! nur für stderr (Diagnose) bleiben deutsch im Code. Angehängte Systemfehler (`{e}`) kommen in
//! der Sprache des Systems.

use crate::ports::{LibraryNotice, LibraryProblem};

pub struct Errors {
    pub no_audio_device: &'static str,
    /// Mit Systemfehler.
    pub audio_device: fn(&str) -> String,
    /// Mit Sample-Format.
    pub sample_format: fn(&str) -> String,
    /// Mit Portname.
    pub output_not_found: fn(&str) -> String,
    /// Portname und Systemfehler.
    pub output_failed: fn(&str, &str) -> String,
    /// Mit Pfad.
    pub no_file_name: fn(&str) -> String,
    /// Mit Dateiname.
    pub not_sf2: fn(&str) -> String,
    /// Dateiname und Grund.
    pub unreadable_sf2: fn(&str, &str) -> String,
    /// Ersatzname eines MIDI-Ports ohne Namen.
    pub midi_device: &'static str,
    /// Die Bibliothek ließ sich nicht lesen (mit Sicherung oder ohne).
    pub library: fn(&LibraryNotice) -> String,
}

pub const DE: Errors = Errors {
    no_audio_device: "kein Audio-Ausgabegerät",
    audio_device: |e| format!("Audiogerät: {e}"),
    sample_format: |format| format!("Audiogerät: Sample-Format {format} nicht unterstützt"),
    output_not_found: |name| format!("MIDI-Ausgang „{name}“ nicht gefunden"),
    output_failed: |name, e| format!("MIDI-Ausgang „{name}“: {e}"),
    no_file_name: |path| format!("{path}: kein Dateiname"),
    not_sf2: |name| format!("{name}: keine SF2-Datei"),
    unreadable_sf2: |name, why| format!("{name}: keine lesbare SF2-Datei ({why})"),
    midi_device: "MIDI-Gerät",
    library: |notice| {
        let why = match &notice.problem {
            LibraryProblem::Unreadable(e) => format!("nicht lesbar ({e})"),
            LibraryProblem::Corrupt(why) => format!("beschädigt ({why})"),
            LibraryProblem::TooNew(schema) => {
                format!("von einer neueren myPiano-Version (Schema {schema})")
            }
        };
        match &notice.backup {
            Ok(name) => {
                format!("Bibliothek {why}: als {name} gesichert, Einstellungen beginnen neu.")
            }
            Err(e) => format!(
                "Bibliothek {why} und nicht gesichert ({e}): Einstellungen werden nicht \
                 gespeichert."
            ),
        }
    },
};

pub const EN: Errors = Errors {
    no_audio_device: "no audio output device",
    audio_device: |e| format!("audio device: {e}"),
    sample_format: |format| format!("audio device: sample format {format} not supported"),
    output_not_found: |name| format!("MIDI output “{name}” not found"),
    output_failed: |name, e| format!("MIDI output “{name}”: {e}"),
    no_file_name: |path| format!("{path}: no file name"),
    not_sf2: |name| format!("{name}: not an SF2 file"),
    unreadable_sf2: |name, why| format!("{name}: not a readable SF2 file ({why})"),
    midi_device: "MIDI device",
    library: |notice| {
        let why = match &notice.problem {
            LibraryProblem::Unreadable(e) => format!("can't be read ({e})"),
            LibraryProblem::Corrupt(why) => format!("is damaged ({why})"),
            LibraryProblem::TooNew(schema) => {
                format!("is from a newer myPiano version (schema {schema})")
            }
        };
        match &notice.backup {
            Ok(name) => {
                format!("The library {why}. Saved a copy as {name}, settings start over.")
            }
            Err(e) => format!(
                "The library {why} and couldn't be backed up ({e}). Settings won't be saved."
            ),
        }
    },
};
