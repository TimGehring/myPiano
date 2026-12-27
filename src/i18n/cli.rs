//! Kommandozeile: `--help` und Meldungen zu falschen Schaltern (vor dem Fenster, ohne
//! gespeicherte Wahl: folgt ab Phase c der Systemsprache).

pub struct Cli {
    /// Beschreibung eines Schalters (Name mit `--`).
    pub flag: fn(&str) -> &'static str,
    pub usage: &'static str,
    pub flags: &'static str,
    pub file_args: &'static str,
    pub tooling: &'static str,
    /// Mit Schalter.
    pub needs_value: fn(&str) -> String,
    pub unknown_flag: &'static str,
    pub unexpected_arg: &'static str,
}

pub const DE: Cli = Cli {
    flag: |name| match name {
        "--song" => "PFAD  öffnet diese MIDI-Datei",
        "--soundfont" => "PFAD  diese SoundFont (*.sf2), bis im Menü gewählt wird",
        "--sync-test" => "Klick-Spur statt Song, druckt Puffer und Latenz",
        "--chords" => "druckt die erkannten Akkorde beim Laden",
        "--help" => "diese Hilfe (auch -h)",
        "--version" => "Version (auch -V)",
        _ => "",
    },
    usage: "Aufruf: mypiano [SCHALTER]",
    flags: "Schalter:",
    file_args: "Außerdem: mypiano DATEI.mid öffnet diese MIDI-Datei.",
    tooling: "In Builds mit Runes Werkzeugen (Debug, --features rune/tooling) zusätzlich Runes \
              Schalter, z. B. --snap DATEI.png --scene NAME --at S --size BxH.",
    needs_value: |arg| format!("{arg} braucht einen Wert"),
    unknown_flag: "Unbekannter Schalter",
    unexpected_arg: "Unerwartetes Argument",
};

pub const EN: Cli = Cli {
    flag: |name| match name {
        "--song" => "PATH  open this MIDI file",
        "--soundfont" => "PATH  use this SoundFont (*.sf2) until one is picked in the menu",
        "--sync-test" => "click track instead of a song, prints buffer and latency",
        "--chords" => "print the detected chords when loading",
        "--help" => "this help (also -h)",
        "--version" => "version (also -V)",
        _ => "",
    },
    usage: "Usage: mypiano [OPTIONS]",
    flags: "Options:",
    file_args: "Also: mypiano FILE.mid opens this MIDI file.",
    tooling: "Builds with Rune's tooling (debug, --features rune/tooling) also take Rune's \
              flags, e.g. --snap FILE.png --scene NAME --at S --size WxH.",
    needs_value: |arg| format!("{arg} needs a value"),
    unknown_flag: "Unknown flag",
    unexpected_arg: "Unexpected argument",
};
