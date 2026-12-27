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
