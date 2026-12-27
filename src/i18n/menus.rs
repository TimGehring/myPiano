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
    pub naming: &'static str,
    pub naming_german: &'static str,
    pub naming_english: &'static str,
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
    naming: "Tonnamen",
    naming_german: "Deutsch (H, B)",
    naming_english: "Englisch (B, Bb)",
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
                wie das MB PRO.DX.",
    font_info_touch: "SoundFonts kommen über „SoundFont hinzufügen…“ oder aus der Dateien-App \
                      per „Teilen › myPiano“, MIDI-Ausgänge schicken die Noten an ein Gerät wie \
                      das MB PRO.DX.",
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
    ms: |ms| format!("{ms} ms"),
    font_add: "SoundFont hinzufügen…",
    font_folder: |manager| format!("Ordner im {manager} zeigen"),
    font_folder_none: |manager| format!("Ordner im {manager} zeigen (kein Ordner)"),
    font_song: "Nur für diesen Song",
    font_song_no_song: "Nur für diesen Song (erst einen Song öffnen)",
    font_song_no_source: "Nur für diesen Song (keine Klangquelle)",
};
