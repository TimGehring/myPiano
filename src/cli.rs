//! Kommandozeile: eigene Schalter prüfen, bevor ein Fenster aufgeht.
//!
//! Rune wertet seine eigenen Schalter aus (`--snap`, `--scene`, `--size` …, nur in Builds mit
//! Werkzeugen) und reicht den Rest als `rune::extra_args()` weiter. Ein unbekannter Schalter
//! öffnete sonst einfach das Fenster, mit der echten Bibliothek. Jetzt: Meldung mit den gültigen
//! Schaltern, Exit-Code 2, kein Fenster.

/// Schalter mit Wert (`--song PFAD`).
pub const WITH_VALUE: [(&str, &str); 2] = [
    ("--song", "PFAD  öffnet diese MIDI-Datei"),
    (
        "--soundfont",
        "PFAD  diese SoundFont (*.sf2), bis im Menü gewählt wird",
    ),
];

/// Schalter ohne Wert.
pub const FLAGS: [(&str, &str); 4] = [
    (
        "--sync-test",
        "Klick-Spur statt Song, druckt Puffer und Latenz",
    ),
    ("--chords", "druckt die erkannten Akkorde beim Laden"),
    ("--help", "diese Hilfe (auch -h)"),
    ("--version", "Version (auch -V)"),
];

/// Was `main` tun soll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cli {
    Run,
    Help,
    Version,
    /// Unbekannter Schalter oder fehlender Wert: diese Meldung, Exit-Code 2.
    Invalid(String),
}

/// Vor Rune: `--help`/`-h` und `--version`/`-V` aus den rohen Argumenten (ohne Programmname).
/// Rune beantwortet `--help` in Builds mit Werkzeugen sonst selbst, mit seiner Hilfe.
pub fn early(raw: &[String]) -> Option<Cli> {
    if raw.iter().any(|a| a == "--help" || a == "-h") {
        Some(Cli::Help)
    } else if raw.iter().any(|a| a == "--version" || a == "-V") {
        Some(Cli::Version)
    } else {
        None
    }
}

/// Prüft, was Rune nicht kannte (`rune::extra_args()`). Bloße MIDI-Dateien nur, wo Dateien als
/// Startargumente kommen ([`crate::platform::FILE_ARGS`], Windows).
pub fn check(extra: &[String]) -> Cli {
    check_with(extra, crate::platform::FILE_ARGS)
}

/// [`check`] mit `file_args`: bloße Pfade auf `.mid`/`.midi` erlaubt (Doppelklick im Explorer
/// startet `mypiano.exe PFAD`).
pub fn check_with(extra: &[String], file_args: bool) -> Cli {
    let mut args = extra.iter();
    while let Some(arg) = args.next() {
        let arg = arg.as_str();
        if WITH_VALUE.iter().any(|(name, _)| *name == arg) {
            match args.next() {
                Some(v) if !v.starts_with("--") => {}
                _ => return Cli::Invalid(format!("{arg} braucht einen Wert\n\n{}", usage())),
            }
        } else if FLAGS.iter().any(|(name, _)| *name == arg) || ["-h", "-V"].contains(&arg) {
        } else if arg.starts_with("-psn_") {
            // macOS hängt beim Start aus dem Finder manchmal eine Prozessnummer an.
        } else if file_args && is_midi_path(arg) {
            // Windows: Datei per Doppelklick oder „Öffnen mit“.
        } else {
            let what = if arg.starts_with('-') {
                "Unbekannter Schalter"
            } else {
                "Unerwartetes Argument"
            };
            return Cli::Invalid(format!("{what}: {arg}\n\n{}", usage()));
        }
    }
    Cli::Run
}

/// Endet auf `.mid`/`.midi` (ohne Groß-/Kleinschreibung) und ist kein Schalter.
fn is_midi_path(arg: &str) -> bool {
    !arg.starts_with('-')
        && std::path::Path::new(arg).extension().is_some_and(|ext| {
            crate::MIDI_EXTENSIONS
                .iter()
                .any(|m| ext.eq_ignore_ascii_case(m))
        })
}

/// Erste bloße MIDI-Datei unter den Argumenten (nicht der Wert eines Schalters wie `--song`).
pub fn file_arg(extra: &[String]) -> Option<&str> {
    let mut args = extra.iter();
    while let Some(arg) = args.next() {
        if WITH_VALUE.iter().any(|(name, _)| *name == arg) {
            args.next();
        } else if is_midi_path(arg) {
            return Some(arg);
        }
    }
    None
}

/// Liste der gültigen Schalter.
pub fn usage() -> String {
    let mut out = String::from("Aufruf: mypiano [SCHALTER]\n\nSchalter:\n");
    for (name, help) in WITH_VALUE.iter().chain(&FLAGS) {
        out.push_str(&format!("  {name} {help}\n"));
    }
    if crate::platform::FILE_ARGS {
        out.push_str("\nAußerdem: mypiano DATEI.mid öffnet diese MIDI-Datei.\n");
    }
    out.push_str(
        "\nIn Builds mit Runes Werkzeugen (Debug, --features rune/tooling) zusätzlich Runes \
         Schalter, z. B. --snap DATEI.png --scene NAME --at S --size BxH.\n",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn known_switches_run() {
        assert_eq!(check(&args(&[])), Cli::Run);
        assert_eq!(
            check(&args(&[
                "--song",
                "a.mid",
                "--chords",
                "--soundfont",
                "x.sf2"
            ])),
            Cli::Run
        );
        assert_eq!(check(&args(&["--sync-test", "-psn_0_12345"])), Cli::Run);
    }

    #[test]
    fn unknown_switches_are_rejected_with_the_list() {
        for bad in [
            &["--bogus"][..],
            &["--song"],
            &["--song", "--chords"],
            &["datei.mid"],
        ] {
            // Wie auf macOS: keine bloßen Dateien.
            let Cli::Invalid(msg) = check_with(&args(bad), false) else {
                panic!("{bad:?} gilt als gültig");
            };
            for (name, _) in WITH_VALUE.iter().chain(&FLAGS) {
                assert!(msg.contains(name), "{bad:?}: {name} fehlt in\n{msg}");
            }
        }
        let Cli::Invalid(msg) = check(&args(&["--bogus"])) else {
            unreachable!()
        };
        assert!(msg.starts_with("Unbekannter Schalter: --bogus"), "{msg}");
    }

    #[test]
    fn help_and_version_come_first() {
        assert_eq!(early(&args(&["--bogus", "--help"])), Some(Cli::Help));
        assert_eq!(early(&args(&["-V"])), Some(Cli::Version));
        assert_eq!(early(&args(&["--song", "a.mid"])), None);
    }

    /// Windows (Schritt 19): Der Explorer startet `mypiano.exe PFAD`. Bloße MIDI-Dateien gelten
    /// dann, andere Argumente weiter nicht; die erste Datei (nicht der Wert von `--song`) wird
    /// geöffnet.
    #[test]
    fn file_arguments_are_accepted_where_files_come_as_arguments() {
        let file = r"C:\Users\x\Noten\Für Elise.MID";
        assert_eq!(check_with(&args(&[file]), true), Cli::Run);
        assert_eq!(check_with(&args(&["b.midi", "--chords"]), true), Cli::Run);
        assert!(matches!(
            check_with(&args(&["notes.txt"]), true),
            Cli::Invalid(_)
        ));
        assert!(matches!(
            check_with(&args(&["-x.mid"]), true),
            Cli::Invalid(_)
        ));
        assert!(matches!(check_with(&args(&[file]), false), Cli::Invalid(_)));
        assert_eq!(file_arg(&args(&[file])), Some(file));
        assert_eq!(
            file_arg(&args(&["--song", "a.mid", "b.mid"])),
            Some("b.mid")
        );
        assert_eq!(file_arg(&args(&["--song", "a.mid"])), None);
        assert_eq!(file_arg(&args(&["--chords"])), None);
    }
}
