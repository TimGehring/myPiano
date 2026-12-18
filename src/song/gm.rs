//! Deutsche Namen der 128 General-MIDI-Instrumente (Programm 0–127, 0-basiert).

const NAMES: [&str; 128] = [
    // Klavier 0–7
    "Akustischer Flügel",
    "Heller Flügel",
    "E-Flügel",
    "Honky-Tonk-Klavier",
    "E-Piano 1",
    "E-Piano 2",
    "Cembalo",
    "Clavinet",
    // Chromatische Perkussion 8–15
    "Celesta",
    "Glockenspiel",
    "Spieluhr",
    "Vibraphon",
    "Marimba",
    "Xylophon",
    "Röhrenglocken",
    "Hackbrett",
    // Orgel 16–23
    "Zugriegelorgel",
    "Perkussive Orgel",
    "Rockorgel",
    "Kirchenorgel",
    "Harmonium",
    "Akkordeon",
    "Mundharmonika",
    "Bandoneon",
    // Gitarre 24–31
    "Nylongitarre",
    "Stahlsaitengitarre",
    "Jazzgitarre",
    "E-Gitarre (clean)",
    "E-Gitarre (gedämpft)",
    "Verzerrte Gitarre",
    "Distortion-Gitarre",
    "Gitarren-Flageolett",
    // Bass 32–39
    "Akustikbass",
    "E-Bass (Finger)",
    "E-Bass (Plektrum)",
    "Bundloser Bass",
    "Slap-Bass 1",
    "Slap-Bass 2",
    "Synth-Bass 1",
    "Synth-Bass 2",
    // Streicher 40–47
    "Violine",
    "Viola",
    "Cello",
    "Kontrabass",
    "Streicher-Tremolo",
    "Streicher-Pizzicato",
    "Harfe",
    "Pauken",
    // Ensemble 48–55
    "Streicher 1",
    "Streicher 2",
    "Synth-Streicher 1",
    "Synth-Streicher 2",
    "Chor Aah",
    "Gesang Ooh",
    "Synth-Gesang",
    "Orchesterschlag",
    // Blech 56–63
    "Trompete",
    "Posaune",
    "Tuba",
    "Gedämpfte Trompete",
    "Waldhorn",
    "Blechbläser",
    "Synth-Blech 1",
    "Synth-Blech 2",
    // Rohrblatt 64–71
    "Sopransaxophon",
    "Altsaxophon",
    "Tenorsaxophon",
    "Baritonsaxophon",
    "Oboe",
    "Englischhorn",
    "Fagott",
    "Klarinette",
    // Flöten 72–79
    "Piccoloflöte",
    "Querflöte",
    "Blockflöte",
    "Panflöte",
    "Flaschenflöte",
    "Shakuhachi",
    "Pfeifen",
    "Okarina",
    // Synth-Lead 80–87
    "Synth-Lead (Rechteck)",
    "Synth-Lead (Sägezahn)",
    "Synth-Lead (Calliope)",
    "Synth-Lead (Chiff)",
    "Synth-Lead (Charang)",
    "Synth-Lead (Gesang)",
    "Synth-Lead (Quinten)",
    "Synth-Lead (Bass + Lead)",
    // Synth-Pad 88–95
    "Synth-Pad (New Age)",
    "Synth-Pad (warm)",
    "Synth-Pad (Polysynth)",
    "Synth-Pad (Chor)",
    "Synth-Pad (gestrichen)",
    "Synth-Pad (metallisch)",
    "Synth-Pad (Halo)",
    "Synth-Pad (Sweep)",
    // Synth-Effekte 96–103
    "Effekt (Regen)",
    "Effekt (Soundtrack)",
    "Effekt (Kristall)",
    "Effekt (Atmosphäre)",
    "Effekt (Helligkeit)",
    "Effekt (Goblins)",
    "Effekt (Echos)",
    "Effekt (Sci-Fi)",
    // Ethnisch 104–111
    "Sitar",
    "Banjo",
    "Shamisen",
    "Koto",
    "Kalimba",
    "Dudelsack",
    "Fiddle",
    "Shanai",
    // Perkussiv 112–119
    "Glöckchen",
    "Agogo",
    "Steel Drums",
    "Holzblock",
    "Taiko",
    "Tom-Tom",
    "Synth-Drum",
    "Becken rückwärts",
    // Geräusche 120–127
    "Gitarrengeräusch",
    "Atemgeräusch",
    "Meeresrauschen",
    "Vogelgezwitscher",
    "Telefonklingeln",
    "Hubschrauber",
    "Applaus",
    "Schuss",
];

/// Deutscher GM-Name für Programm `program` (0–127; größere Werte werden auf 7 Bit gekürzt).
pub fn instrument_name(program: u8) -> &'static str {
    NAMES[usize::from(program & 0x7f)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cover_all_programs() {
        assert_eq!(instrument_name(0), "Akustischer Flügel");
        assert_eq!(instrument_name(33), "E-Bass (Finger)");
        assert_eq!(instrument_name(40), "Violine");
        assert_eq!(instrument_name(127), "Schuss");
        let mut unique = NAMES.to_vec();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), 128, "jeder Name nur einmal");
    }
}
