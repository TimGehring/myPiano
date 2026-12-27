//! Prüfungen der Texttabelle (i18n Phase d): Die englische Tabelle enthält kein Deutsch, und
//! kein Feld ist aus Versehen in beiden Sprachen gleich. Liest die Quelltexte unter
//! `src/i18n/`, weil die Felder als Struct-Felder nicht aufzählbar sind.

/// Wörter, die nur deutsch sind (klein, ganze Wörter). Englische Gleichschreibungen wie „Tempo“,
/// „Start“ oder „Hand“ fehlen absichtlich.
const GERMAN_WORDS: &[&str] = &[
    "und",
    "der",
    "die",
    "das",
    "den",
    "dem",
    "nicht",
    "mit",
    "ohne",
    "oder",
    "ist",
    "ein",
    "eine",
    "einen",
    "aus",
    "auf",
    "bei",
    "für",
    "über",
    "zu",
    "wird",
    "sind",
    "kein",
    "keine",
    "noch",
    "takt",
    "takte",
    "stimme",
    "stimmen",
    "noten",
    "linke",
    "rechte",
    "beide",
    "klang",
    "klangquelle",
    "lautstärke",
    "öffnen",
    "zurück",
    "weiter",
    "wiedergabe",
    "vorzähler",
    "schließen",
    "spielt",
    "spielen",
    "hilfe",
    "ausgang",
    "eingang",
    "taste",
    "tasten",
];

/// Text aus Daten, nicht aus der Oberfläche: Spurnamen in `test.mid`; Sprachnamen im Menü „Aa“
/// stehen absichtlich in ihrer eigenen Sprache.
const DATA_TEXTS: &[&str] = &["Melodie", "Begleitung", "Akkorde", "Deutsch"];

/// Warum `text` nach deutschem Text aussieht (Umlaut, ß oder ein deutsches Wort), sonst `None`.
pub(crate) fn german_leftover(text: &str) -> Option<String> {
    if DATA_TEXTS.contains(&text) {
        return None;
    }
    if let Some(c) = text.chars().find(|c| "äöüÄÖÜß".contains(*c)) {
        return Some(format!("„{c}“"));
    }
    text.split(|c: char| !c.is_alphabetic())
        .map(str::to_lowercase)
        .find(|w| GERMAN_WORDS.contains(&w.as_str()))
        .map(|w| format!("Wort „{w}“"))
}

/// Quelltexte der Bereiche (ohne `mod.rs`, das nur zusammensetzt).
const SOURCES: &[(&str, &str)] = &[
    ("aids", include_str!("aids.rs")),
    ("cli", include_str!("cli.rs")),
    ("errors", include_str!("errors.rs")),
    ("menus", include_str!("menus.rs")),
    ("platform", include_str!("platform.rs")),
    ("practice", include_str!("practice.rs")),
    ("shortcuts", include_str!("shortcuts.rs")),
    ("songs", include_str!("songs.rs")),
    ("sound", include_str!("sound.rs")),
    ("toolbar", include_str!("toolbar.rs")),
    ("touch", include_str!("touch.rs")),
    ("voices", include_str!("voices.rs")),
];

/// Der Block `pub const {name}: … = … {` bis zur schließenden `};` am Zeilenanfang.
fn block<'a>(src: &'a str, name: &str) -> &'a str {
    let start = src
        .find(&format!("pub const {name}: "))
        .unwrap_or_else(|| panic!("kein {name}"));
    let rest = &src[start..];
    &rest[..rest.find("\n};").expect("Blockende")]
}

/// Alle String-Literale eines Blocks, Escapes und Zeilenfortsetzungen (`\` am Zeilenende)
/// aufgelöst; Paare (Feldname, wenn das Literal direkt nach `feld: ` beginnt, Text).
fn literals(block: &str) -> Vec<(Option<&str>, String)> {
    let mut out = Vec::new();
    let mut chars = block.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '\'' {
            // Zeichenliteral wie '"' überspringen (Lebenszeiten gibt es in den Tabellen nicht).
            for (_, c) in chars.by_ref() {
                if c == '\'' {
                    break;
                }
            }
            continue;
        }
        if c != '"' {
            continue;
        }
        let line_start = block[..i].rfind('\n').map_or(0, |n| n + 1);
        let field = block[line_start..i]
            .trim()
            .strip_suffix(':')
            .filter(|f| f.chars().all(|c| c.is_alphanumeric() || c == '_'));
        let mut text = String::new();
        while let Some((_, c)) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next().map(|(_, c)| c) {
                    Some('\n') => {
                        while chars.peek().is_some_and(|(_, c)| c.is_whitespace()) {
                            chars.next();
                        }
                    }
                    Some('n') => text.push('\n'),
                    Some(other) => text.push(other),
                    None => {}
                },
                c => text.push(c),
            }
        }
        out.push((field, text));
    }
    out
}

/// Kein Literal der englischen Tabelle sieht deutsch aus, auch nicht in Funktionen (Platzhalter,
/// Plural, `match`).
#[test]
fn the_english_table_has_no_german() {
    let mut found = Vec::new();
    for (area, src) in SOURCES {
        for (field, text) in literals(block(src, "EN")) {
            if let Some(why) = german_leftover(&text) {
                found.push(format!(
                    "{area}.{}: {why} in „{text}“",
                    field.unwrap_or("…")
                ));
            }
        }
    }
    assert!(found.is_empty(), "Deutsch in EN:\n{}", found.join("\n"));
}

/// In beiden Sprachen gleich sein dürfen nur Namen, Fachwörter und Zeichen.
const SAME_IN_BOTH: &[&str] = &[
    "myPiano",
    "Loop",
    "Tempo",
    "MIDI",
    "SoundFont",
    "Auto",
    "APP",
    "Start",
    "Play",
    "Deutsch",
    "English",
    "Aa",
    "Info",
    "Version",
    "Pause",
    "optional",
    "Loop (L)",
    "↑ / ↓  ±1 ms   ·   Shift  ±10 ms",
];

/// Ein Feld mit festem Text ist in DE und EN verschieden, außer es ist ein Name oder Zeichen
/// ([`SAME_IN_BOTH`], Kürzel wie ⌘O, Zahlen und Einheiten).
#[test]
fn german_and_english_fields_differ() {
    let mut same = Vec::new();
    let mut compared = 0;
    for (area, src) in SOURCES {
        let de = literals(block(src, "DE"));
        let en = literals(block(src, "EN"));
        for (field, de_text) in de.iter().filter_map(|(f, t)| Some((f.as_ref()?, t))) {
            let Some((_, en_text)) = en.iter().find(|(f, _)| f.as_ref() == Some(field)) else {
                continue;
            };
            compared += 1;
            let neutral = SAME_IN_BOTH.contains(&de_text.as_str())
                || !de_text.chars().any(char::is_alphabetic)
                || de_text.chars().count() <= 2
                || de_text.contains('⌘');
            if de_text == en_text && !neutral {
                same.push(format!("{area}.{field}: „{de_text}“"));
            }
        }
    }
    assert!(
        compared > 150,
        "nur {compared} Felder verglichen: Parser kaputt?"
    );
    assert!(same.is_empty(), "gleich in DE und EN:\n{}", same.join("\n"));
}

/// Der Detektor erkennt Deutsch und lässt Englisch in Ruhe; der Parser löst Fortsetzungen auf.
#[test]
fn the_checks_see_what_they_should() {
    assert!(german_leftover(super::DE.voices.heading).is_some());
    assert!(german_leftover("Lautstärke").is_some());
    assert!(german_leftover("Aus").is_some());
    assert!(german_leftover(super::EN.voices.heading).is_none());
    assert!(
        german_leftover("Melodie").is_none(),
        "Spurname aus test.mid"
    );
    let parsed =
        literals("    a: \"eins \\\n       zwei\",\n    b: |x| format!(\"{x} \\\"q\\\"\"),");
    assert_eq!(
        parsed,
        [
            (Some("a"), "eins zwei".to_string()),
            (None, "{x} \"q\"".to_string())
        ]
    );
    let de_found = SOURCES
        .iter()
        .flat_map(|(_, src)| literals(block(src, "DE")))
        .filter(|(_, t)| german_leftover(t).is_some())
        .count();
    assert!(de_found > 100, "Detektor findet in DE nur {de_found} Texte");
}
