//! Menüs: natives Menü (Ablage, Hilfe, Runes Standardeinträge), Menü-Knopf, „Aa“, Geräte-Chip
//! mit Klangquelle und Latenz-Ausgleich.

use rune::Label;

use crate::menu::{FILE_MENU, HELP_MENU};

pub struct Menus {
    /// Runes Menüs und Standardeinträge (wie macOS sie in der Sprache nennt).
    pub system_label: fn(Label<'_>) -> Option<String>,
    pub open: &'static str,
    /// Mit Tastenkürzel.
    pub open_keys: fn(&str) -> String,
    pub recent: &'static str,
    pub no_entries: &'static str,
    /// Mit Songtitel.
    pub missing: fn(&str) -> String,
    pub clear_list: &'static str,
    pub welcome: &'static str,
    pub shortcuts: &'static str,
    pub note_names: &'static str,
    pub chord_marks: &'static str,
    /// Dynamik (Velocity) als Helligkeit der Balken; `_flat`: in dieser Datei ohne Wirkung.
    pub dynamics: &'static str,
    pub dynamics_flat: &'static str,
    /// Pedal-Spur in der Roll; `_none`: die Datei hat kein Haltepedal.
    pub pedal: &'static str,
    pub pedal_none: &'static str,
    pub naming: &'static str,
    /// Tonnamen ohne eigene Wahl: wie die UI-Sprache.
    pub naming_auto: &'static str,
    pub naming_german: &'static str,
    pub naming_english: &'static str,
    /// UI-Sprache; die Sprachen selbst heißen immer in ihrer eigenen Sprache.
    pub language: &'static str,
    pub language_system: &'static str,
    /// Bedienungshilfe des Chips, mit seinem Text.
    pub device_label: fn(&str) -> String,
    /// Chip: Hauptteil und Zusatz nach „–“.
    pub chip_no_input: &'static str,
    pub chip_connect: &'static str,
    pub chip_press_key: &'static str,
    pub chip_loading: &'static str,
    /// Mit Portname.
    pub chip_lost: fn(&str) -> String,
    pub hint_press_key_title: &'static str,
    /// Mit Gerätename.
    pub hint_press_key_body: fn(&str) -> String,
    pub hint_connected_title: fn(&str) -> String,
    pub hint_connected_body: &'static str,
    pub hint_loading_title: &'static str,
    pub hint_loading_body: &'static str,
    pub hint_lost_title: &'static str,
    /// Mit Name der SoundFont, die jetzt spielt.
    pub hint_lost_body: fn(&str) -> String,
    /// Statt eines Namens, wenn keine SoundFont bekannt ist.
    pub the_soundfont: &'static str,
    pub input_header: &'static str,
    pub no_input: &'static str,
    pub play_own: &'static str,
    pub sound_header: &'static str,
    pub font_info: &'static str,
    pub font_info_touch: &'static str,
    pub no_font: &'static str,
    /// Mit SoundFont-Titel.
    pub font_loading: fn(&str) -> String,
    /// Portname, Zusatz („ (öffnet…)“ oder leer).
    pub output: fn(&str, &str) -> String,
    pub output_opening: &'static str,
    pub output_missing: fn(&str) -> String,
    /// Mit Wert in ms.
    pub latency: fn(f64) -> String,
    pub latency_info: &'static str,
    pub latency_less: &'static str,
    pub latency_less_zero: &'static str,
    pub latency_more: &'static str,
    /// Lautstärke der SoundFont: Untermenü-Titel mit Nachjustierung (dB, 0 = Messwert).
    pub level: fn(f64) -> String,
    /// Mit gemessenem Ausgleich (dB) gegenüber GeneralUser GS.
    pub level_info: fn(f64) -> String,
    pub level_quieter: &'static str,
    pub level_quieter_min: &'static str,
    pub level_louder: &'static str,
    pub level_louder_max: &'static str,
    /// Stufe (dB, 0 = Messwert).
    pub level_step: fn(f64) -> String,
    pub ms: fn(f64) -> String,
    pub font_add: &'static str,
    /// Mit Dateimanager („Finder“, „Explorer“).
    pub font_folder: fn(&str) -> String,
    pub font_folder_none: fn(&str) -> String,
    pub font_song: &'static str,
    pub font_song_no_song: &'static str,
    pub font_song_no_source: &'static str,
}

pub const DE: Menus = Menus {
    system_label: |label| {
        let name = match label {
            Label::Menu(FILE_MENU) => "Ablage",
            Label::Menu("Edit") => "Bearbeiten",
            Label::Menu("Window") => "Fenster",
            Label::Menu(HELP_MENU) => "Hilfe",
            Label::Cut => "Ausschneiden",
            Label::Copy => "Kopieren",
            Label::Paste => "Einsetzen",
            Label::SelectAll => "Alles auswählen",
            Label::Undo => "Widerrufen",
            Label::Redo => "Wiederholen",
            Label::Minimize => "Im Dock ablegen",
            Label::Zoom => "Zoomen",
            Label::Close => "Schließen",
            Label::BringAllToFront => "Alle nach vorne bringen",
            Label::StartDictation => "Diktat starten …",
            Label::EmojiAndSymbols => "Emoji & Symbole",
            Label::Services => "Dienste",
            Label::HideOthers => "Andere ausblenden",
            Label::ShowAll => "Alle einblenden",
            Label::About(app) => return Some(format!("Über {app}")),
            Label::Hide(app) => return Some(format!("{app} ausblenden")),
            Label::Quit(app) => return Some(format!("{app} beenden")),
            _ => return None,
        };
        Some(name.to_string())
    },
    open: "Öffnen…",
    open_keys: |keys| format!("Öffnen… ({keys})"),
    recent: "Zuletzt geöffnet",
    no_entries: "Keine Einträge",
    missing: |title| format!("{title} (nicht gefunden)"),
    clear_list: "Liste leeren",
    welcome: "Erste Schritte",
    shortcuts: "Tastenkürzel… (?)",
    note_names: "Notennamen",
    chord_marks: "Akkorde in der Roll",
    dynamics: "Dynamik (Anschlagstärke)",
    dynamics_flat: "Dynamik (in dieser Datei kaum Unterschiede)",
    pedal: "Pedal",
    pedal_none: "Pedal (nicht in dieser Datei)",
    naming: "Tonnamen",
    naming_auto: "Wie Sprache",
    naming_german: "Deutsch (H, B)",
    naming_english: "Englisch (B, Bb)",
    language: "Sprache",
    language_system: "Wie System",
    device_label: |state| format!("MIDI-Keyboard und Klangquelle: {state}"),
    chip_no_input: "Kein MIDI-Keyboard",
    chip_connect: "anschließen",
    chip_press_key: "Taste drücken",
    chip_loading: "lädt…",
    chip_lost: |port| format!("{port} getrennt"),
    hint_press_key_title: "Noch nicht verbunden",
    hint_press_key_body: |name| {
        format!(
            "Drück eine Taste am „{name}“, damit myPiano es als Keyboard nutzt. Geräte, die \
             keine Noten senden (z. B. Soundmodule), werden so nicht verwechselt."
        )
    },
    hint_connected_title: |name| format!("MIDI-Keyboard: {name}"),
    hint_connected_body: "Klick für Eingang und Klangquelle.",
    hint_loading_title: "Neue Klänge werden geladen",
    hint_loading_body: "Bis dahin spielt die bisherige Klangquelle weiter. Die Wiedergabe läuft \
                        ohne Unterbrechung.",
    hint_lost_title: "MIDI-Ausgang nicht mehr erreichbar",
    hint_lost_body: |font| {
        format!(
            "myPiano spielt jetzt mit „{font}“. Steck das Gerät wieder ein und wähl es unter \
             Klangquelle."
        )
    },
    the_soundfont: "der SoundFont",
    input_header: "Eingabe (Keyboard)",
    no_input: "Kein MIDI-Eingang gefunden",
    play_own: "Meine Töne über die App spielen",
    sound_header: "Klangquelle",
    font_info: "SoundFonts liegen auf dem Mac, MIDI-Ausgänge schicken die Noten an ein Gerät \
                wie ein Digitalpiano oder Soundmodul.",
    font_info_touch: "SoundFonts kommen über „SoundFont hinzufügen…“ oder aus der Dateien-App \
                      per „Teilen › myPiano“, MIDI-Ausgänge schicken die Noten an ein Gerät wie \
                      ein Digitalpiano oder Soundmodul.",
    no_font: "Keine SoundFont im Ordner – „SoundFont hinzufügen…“ wählen",
    font_loading: |title| format!("{title} (lädt…)"),
    output: |port, suffix| format!("{port} (MIDI-Ausgang){suffix}"),
    output_opening: " (öffnet…)",
    output_missing: |port| format!("{port} (MIDI-Ausgang, nicht angeschlossen)"),
    latency: |ms| format!("Latenz-Ausgleich: {ms} ms"),
    latency_info: "Externe Geräte klingen etwas später. Stell den Wert so ein, dass Klang und \
                   Aufleuchten der Taste zusammenfallen (typisch 10–20 ms).",
    latency_less: "1 ms weniger",
    latency_less_zero: "1 ms weniger (schon 0 ms)",
    latency_more: "1 ms mehr",
    level: |db| {
        if db == 0.0 {
            "Lautstärke: Messwert".into()
        } else {
            format!("Lautstärke: Messwert {}", de_db(db))
        }
    },
    level_info: |db| {
        format!(
            "Gemessen: {} gegenüber GeneralUser GS. Klingt sie dir zu leise oder zu laut, hier \
             nachjustieren (gilt für diese SoundFont).",
            de_db(db)
        )
    },
    level_quieter: "1 dB leiser",
    level_quieter_min: "1 dB leiser (schon −12 dB)",
    level_louder: "1 dB lauter",
    level_louder_max: "1 dB lauter (schon +12 dB)",
    level_step: |db| {
        if db == 0.0 {
            "Messwert".into()
        } else {
            de_db(db)
        }
    },
    ms: |ms| format!("{ms} ms"),
    font_add: "SoundFont hinzufügen…",
    font_folder: |manager| format!("Ordner im {manager} zeigen"),
    font_folder_none: |manager| format!("Ordner im {manager} zeigen (kein Ordner)"),
    font_song: "Nur für diesen Song",
    font_song_no_song: "Nur für diesen Song (erst einen Song öffnen)",
    font_song_no_source: "Nur für diesen Song (keine Klangquelle)",
};

pub const EN: Menus = Menus {
    // Rune nennt seine Menüs und Standardeinträge selbst englisch.
    system_label: |_| None,
    open: "Open…",
    open_keys: |keys| format!("Open… ({keys})"),
    recent: "Open Recent",
    no_entries: "No items",
    missing: |title| format!("{title} (not found)"),
    clear_list: "Clear Menu",
    welcome: "Getting Started",
    shortcuts: "Keyboard Shortcuts… (?)",
    note_names: "Show note names",
    chord_marks: "Chords on the notes",
    dynamics: "Dynamics (velocity)",
    dynamics_flat: "Dynamics (flat in this file)",
    pedal: "Sustain pedal",
    pedal_none: "Sustain pedal (not in this file)",
    naming: "Note naming",
    naming_auto: "Same as language",
    naming_german: "German (H, B)",
    naming_english: "English (B, Bb)",
    language: "Language",
    language_system: "Same as system",
    device_label: |state| format!("MIDI keyboard and sound: {state}"),
    chip_no_input: "No MIDI keyboard",
    chip_connect: "connect one",
    chip_press_key: "press a key",
    chip_loading: "loading…",
    chip_lost: |port| format!("{port} disconnected"),
    hint_press_key_title: "Not connected yet",
    hint_press_key_body: |name| {
        format!(
            "Press a key on “{name}” so myPiano uses it as your keyboard. That way, devices that send no notes (sound modules, for example) aren't mistaken for one."
        )
    },
    hint_connected_title: |name| format!("MIDI keyboard: {name}"),
    hint_connected_body: "Click for input and sound.",
    hint_loading_title: "Loading new sounds",
    hint_loading_body: "The current sound keeps playing until then. Playback isn't interrupted.",
    hint_lost_title: "MIDI output no longer available",
    hint_lost_body: |font| {
        format!(
            "myPiano now plays with “{font}”. Plug the device back in and pick it under Sound source."
        )
    },
    the_soundfont: "the SoundFont",
    input_header: "Input (keyboard)",
    no_input: "No MIDI input found",
    play_own: "Play my notes through the app",
    sound_header: "Sound source",
    font_info: "SoundFonts are files on your Mac. MIDI outputs send the notes to a device such as a digital piano or sound module.",
    font_info_touch: "Add SoundFonts with “Add SoundFont…” or from the Files app with “Share › myPiano”. MIDI outputs send the notes to a device such as a digital piano or sound module.",
    no_font: "No SoundFont in the folder – choose “Add SoundFont…”",
    font_loading: |title| format!("{title} (loading…)"),
    output: |port, suffix| format!("{port} (MIDI output){suffix}"),
    output_opening: " (opening…)",
    output_missing: |port| format!("{port} (MIDI output, not connected)"),
    latency: |ms| format!("Latency offset: {ms} ms"),
    latency_info: "External devices sound slightly later. Set the value so the sound and the key lighting up happen together (typically 10–20 ms).",
    latency_less: "1 ms less",
    latency_less_zero: "1 ms less (already 0 ms)",
    latency_more: "1 ms more",
    level: |db| {
        if db == 0.0 {
            "Volume: as measured".into()
        } else {
            format!("Volume: as measured {}", en_db(db))
        }
    },
    level_info: |db| {
        format!(
            "Measured: {} relative to GeneralUser GS. If it sounds too quiet or too loud, adjust \
             it here (applies to this SoundFont).",
            en_db(db)
        )
    },
    level_quieter: "1 dB quieter",
    level_quieter_min: "1 dB quieter (already −12 dB)",
    level_louder: "1 dB louder",
    level_louder_max: "1 dB louder (already +12 dB)",
    level_step: |db| {
        if db == 0.0 {
            "As measured".into()
        } else {
            en_db(db)
        }
    },
    ms: |ms| format!("{ms} ms"),
    font_add: "Add SoundFont…",
    font_folder: |manager| format!("Show folder in {manager}"),
    font_folder_none: |manager| format!("Show folder in {manager} (no folder)"),
    font_song: "For this song only",
    font_song_no_song: "For this song only (open a song first)",
    font_song_no_source: "For this song only (no sound source)",
};

/// Dezibel mit Vorzeichen (echtes Minus), ganze Werte ohne Nachkomma: „+2 dB“, „−11,7 dB“.
fn en_db(db: f64) -> String {
    let text = if db.fract() == 0.0 {
        format!("{db:+.0}")
    } else {
        format!("{db:+.1}")
    };
    format!("{} dB", text.replace('-', "−"))
}

/// Wie [`en_db`] mit deutschem Komma.
fn de_db(db: f64) -> String {
    en_db(db).replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decibels_have_a_real_minus_and_the_local_decimal_mark() {
        assert_eq!((DE.level)(0.0), "Lautstärke: Messwert");
        assert_eq!((DE.level)(2.0), "Lautstärke: Messwert +2 dB");
        assert_eq!((EN.level)(-3.0), "Volume: as measured −3 dB");
        assert!((DE.level_info)(-11.7).starts_with("Gemessen: −11,7 dB"));
        assert!((EN.level_info)(-11.7).starts_with("Measured: −11.7 dB"));
        assert_eq!((EN.level_step)(0.0), "As measured");
        assert_eq!((DE.level_step)(6.0), "+6 dB");
    }
}
