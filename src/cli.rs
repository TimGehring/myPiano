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

/// Prüft, was Rune nicht kannte (`rune::extra_args()`).
pub fn check(extra: &[String]) -> Cli {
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

/// Liste der gültigen Schalter.
pub fn usage() -> String {
    let mut out = String::from("Aufruf: mypiano [SCHALTER]\n\nSchalter:\n");
    for (name, help) in WITH_VALUE.iter().chain(&FLAGS) {
        out.push_str(&format!("  {name} {help}\n"));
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
            let Cli::Invalid(msg) = check(&args(bad)) else {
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
}
