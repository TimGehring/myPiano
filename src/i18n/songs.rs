//! Songs: Startbildschirm („Zuletzt geöffnet“), erster Start, Öffnen und Speichern.

use crate::library::Ago;

pub struct Songs {
    pub recent: &'static str,
    pub drop_hint: &'static str,
    pub drop_hint_touch: &'static str,
    pub open_ellipsis: &'static str,
    pub no_recent: &'static str,
    pub not_found: &'static str,
    /// Mit Songtitel.
    pub remove_from_list: fn(&str) -> String,
    pub file_missing_title: &'static str,
    pub file_missing_body: &'static str,
    pub open_title: fn(&str) -> String,
    /// Dauer („3:25“) und wie lange her.
    pub recent_detail: fn(&str, Ago) -> String,
    /// Songtitel und Grund.
    pub not_opened: fn(&str, &str) -> String,
    /// OS-Fehler bzw. MIDI-Fehler angehängt.
    pub unreadable: fn(&str) -> String,
    pub not_midi: fn(&str) -> String,
    /// Grund, wenn eine geteilte Datei keine MIDI-Datei ist.
    pub no_midi_file: &'static str,
    pub save_failed: &'static str,
    pub welcome_title: &'static str,
    pub welcome_subtitle: &'static str,
    pub welcome_subtitle_first: &'static str,
    pub step_open: &'static str,
    pub tag_now: &'static str,
    pub step_open_text: &'static str,
    pub step_open_text_windows: &'static str,
    pub step_open_text_touch: &'static str,
    pub step_voices: &'static str,
    pub tag_automatic: &'static str,
    pub step_voices_text: &'static str,
    pub step_voices_text_touch: &'static str,
    pub step_keyboard: &'static str,
    pub tag_connected: &'static str,
    pub tag_optional: &'static str,
    pub step_keyboard_text: &'static str,
    pub choose_file: &'static str,
    pub drop_here: &'static str,
    pub drop_here_touch: &'static str,
    /// Vor und nach der Taste „?“.
    pub tip_before: &'static str,
    pub tip_after: &'static str,
    pub close: &'static str,
    pub close_esc: &'static str,
}

pub const DE: Songs = Songs {
    recent: "Zuletzt geöffnet",
    drop_hint: "Song wählen, öffnen oder eine MIDI-Datei ins Fenster ziehen",
    drop_hint_touch: "Song wählen oder öffnen",
    open_ellipsis: "Öffnen…",
    no_recent: "Noch keine Songs geöffnet",
    not_found: "nicht gefunden",
    remove_from_list: |title| format!("{title} aus der Liste entfernen"),
    file_missing_title: "Datei nicht gefunden",
    file_missing_body: "Sie wurde verschoben oder gelöscht. Entferne sie mit × aus der Liste \
                        oder öffne sie neu über „Öffnen…“.",
    open_title: |title| format!("{title} öffnen"),
    recent_detail: |duration, ago| {
        let unit = |n: u64, one: &str, many: &str| {
            if n == 1 {
                format!("vor 1 {one}")
            } else {
                format!("vor {n} {many}")
            }
        };
        let ago = match ago {
            Ago::JustNow => "gerade eben".to_string(),
            Ago::Minutes(n) => unit(n, "Minute", "Minuten"),
            Ago::Hours(n) => unit(n, "Stunde", "Stunden"),
            Ago::Yesterday => "gestern".to_string(),
            Ago::Days(n) => unit(n, "Tag", "Tagen"),
            Ago::Weeks(n) => unit(n, "Woche", "Wochen"),
            Ago::Months(n) => unit(n, "Monat", "Monaten"),
            Ago::Years(n) => unit(n, "Jahr", "Jahren"),
        };
        format!("{duration} · zuletzt geübt {ago}")
    },
    not_opened: |title, why| format!("{title} nicht geöffnet: {why}"),
    unreadable: |e| format!("Datei nicht lesbar: {e}"),
    not_midi: |e| format!("keine gültige MIDI-Datei: {e}"),
    no_midi_file: "keine MIDI-Datei",
    save_failed: "Einstellungen nicht gespeichert",
    welcome_title: "Willkommen bei myPiano",
    welcome_subtitle: "In drei Schritten zum ersten Üben.",
    welcome_subtitle_first: "In drei Schritten zum ersten Üben. Diese Übersicht verschwindet, \
                             sobald du einen Song geöffnet hast.",
    step_open: "Song öffnen",
    tag_now: "jetzt",
    step_open_text: "Eine MIDI-Datei (.mid) hier hineinziehen oder „Öffnen“ wählen. Doppelklick \
                     im Finder geht auch.",
    step_open_text_windows: "Eine MIDI-Datei (.mid) hier hineinziehen oder „Öffnen“ wählen. \
                             Doppelklick im Explorer geht auch.",
    step_open_text_touch: "Eine MIDI-Datei (.mid) über „Datei auswählen…“ öffnen. Aus der \
                           Dateien-App geht auch „Teilen › myPiano“.",
    step_voices: "Stimmen prüfen",
    tag_automatic: "automatisch",
    step_voices_text: "myPiano erkennt das Klavier und zeigt es an. Die Band spielt leise mit. \
                       Links in der Seitenleiste kannst du das ändern.",
    step_voices_text_touch: "myPiano erkennt das Klavier und zeigt es an. Die Band spielt leise \
                             mit. Im Panel ☰ kannst du das ändern.",
    step_keyboard: "Keyboard anschließen",
    tag_connected: "verbunden",
    tag_optional: "optional",
    step_keyboard_text: "Mit einem MIDI-Keyboard spielst du mit: Der Warte-Modus hält an, bis \
                         du die richtige Taste triffst.",
    choose_file: "Datei auswählen…",
    drop_here: "MIDI-Datei hierher ziehen",
    drop_here_touch: "MIDI-Datei öffnen",
    tip_before: "Tipp: Drück",
    tip_after: "für alle Tastenkürzel. Diese Übersicht findest du später unter Hilfe → Erste \
                Schritte.",
    close: "Schließen",
    close_esc: "Schließen (Esc)",
};

pub const EN: Songs = Songs {
    recent: "Recent",
    drop_hint: "Pick a song, open one or drop a MIDI file on the window",
    drop_hint_touch: "Pick or open a song",
    open_ellipsis: "Open…",
    no_recent: "No songs opened yet",
    not_found: "not found",
    remove_from_list: |title| format!("Remove {title} from the list"),
    file_missing_title: "File not found",
    file_missing_body: "It was moved or deleted. Remove it from the list with × or open it \
                        again with “Open…”.",
    open_title: |title| format!("Open {title}"),
    recent_detail: |duration, ago| {
        let unit = |n: u64, one: &str, many: &str| {
            if n == 1 {
                format!("1 {one} ago")
            } else {
                format!("{n} {many} ago")
            }
        };
        let ago = match ago {
            Ago::JustNow => "just now".to_string(),
            Ago::Minutes(n) => unit(n, "minute", "minutes"),
            Ago::Hours(n) => unit(n, "hour", "hours"),
            Ago::Yesterday => "yesterday".to_string(),
            Ago::Days(n) => unit(n, "day", "days"),
            Ago::Weeks(n) => unit(n, "week", "weeks"),
            Ago::Months(n) => unit(n, "month", "months"),
            Ago::Years(n) => unit(n, "year", "years"),
        };
        format!("{duration} · practiced {ago}")
    },
    not_opened: |title, why| format!("Couldn't open {title}: {why}"),
    unreadable: |e| format!("can't read the file: {e}"),
    not_midi: |e| format!("not a valid MIDI file: {e}"),
    no_midi_file: "not a MIDI file",
    save_failed: "Settings not saved",
    welcome_title: "Welcome to myPiano",
    welcome_subtitle: "Three steps to your first practice.",
    welcome_subtitle_first: "Three steps to your first practice. This overview goes away once \
                             you open a song.",
    step_open: "Open a song",
    tag_now: "now",
    step_open_text: "Drop a MIDI file (.mid) here or choose “Open”. Double-clicking it in the \
                     Finder works too.",
    step_open_text_windows: "Drop a MIDI file (.mid) here or choose “Open”. Double-clicking it \
                             in Explorer works too.",
    step_open_text_touch: "Open a MIDI file (.mid) with “Choose file…”. From the Files app, \
                           “Share › myPiano” works too.",
    step_voices: "Check the voices",
    tag_automatic: "automatic",
    step_voices_text: "myPiano finds the piano and shows it. The band plays along quietly. \
                       You can change this in the sidebar on the left.",
    step_voices_text_touch: "myPiano finds the piano and shows it. The band plays along \
                             quietly. You can change this in the ☰ panel.",
    step_keyboard: "Connect a keyboard",
    tag_connected: "connected",
    tag_optional: "optional",
    step_keyboard_text: "With a MIDI keyboard you play along: Wait mode pauses until you hit \
                         the right key.",
    choose_file: "Choose file…",
    drop_here: "Drop a MIDI file here",
    drop_here_touch: "Open a MIDI file",
    tip_before: "Tip: Press",
    tip_after: "for all keyboard shortcuts. You'll find this overview later under Help → \
                Getting Started.",
    close: "Close",
    close_esc: "Close (Esc)",
};
