//! Ton und Geräte: Hinweise über der Roll (Laden, ohne Ton, Gerät getrennt, iPad-Speicher),
//! Sync-Test.

pub struct Sound {
    pub loading: &'static str,
    /// Mit Systemfehler.
    pub load_not_started: fn(&str) -> String,
    pub load_aborted: fn(&str) -> String,
    pub no_font_dir: &'static str,
    /// Mit Ordner.
    pub no_font_in: fn(&str) -> String,
    /// Mit Grund.
    pub output_fallback: fn(&str) -> String,
    pub font_not_loaded: fn(&str) -> String,
    pub no_sound: fn(&str) -> String,
    /// Mit Portname.
    pub output_lost: fn(&str) -> String,
    pub font_not_added_no_dir: &'static str,
    pub font_not_added: fn(&str) -> String,
    /// Anzahl der Instrumente, die der SoundFont fehlen (mindestens 1).
    pub instruments_missing: fn(usize) -> String,
    pub keyboard_lost: &'static str,
    pub interrupted: &'static str,
    pub memory: &'static str,
    pub small_font: &'static str,
    pub reconnect: &'static str,
    pub port_back: fn(&str) -> String,
    pub port_back_body: &'static str,
    pub port_missing: fn(&str) -> String,
    pub port_missing_body: &'static str,
    pub latency: &'static str,
    pub latency_keys: &'static str,
    pub latency_no_output: &'static str,
    /// Loop-Takte in der Fortschrittsleiste (Anfang, Ende).
    pub loop_bars: fn(usize, usize) -> String,
}

pub const DE: Sound = Sound {
    loading: "Lädt Klänge…",
    load_not_started: |e| format!("Laden nicht gestartet: {e}"),
    load_aborted: |e| format!("Laden abgebrochen ({e})"),
    no_font_dir: "kein SoundFont-Ordner",
    no_font_in: |dir| format!("keine SoundFont (*.sf2) in {dir}"),
    output_fallback: |reason| format!("{reason} – Klangquelle zurück auf die SoundFont"),
    font_not_loaded: |reason| format!("SoundFont nicht geladen: {reason}"),
    no_sound: |reason| format!("Ohne Ton: {reason}. SoundFont per --soundfont PFAD angeben."),
    output_lost: |port| {
        format!("MIDI-Ausgang „{port}“ getrennt – Wiedergabe angehalten, zurück auf die SoundFont")
    },
    font_not_added_no_dir: "SoundFont nicht hinzugefügt: kein SoundFont-Ordner",
    font_not_added: |e| format!("SoundFont nicht hinzugefügt: {e}"),
    instruments_missing: |n| match n {
        1 => "1 Instrument fehlt in dieser SoundFont".to_string(),
        n => format!("{n} Instrumente fehlen in dieser SoundFont"),
    },
    keyboard_lost: "MIDI-Keyboard getrennt – Wiedergabe angehalten",
    interrupted: "Ton unterbrochen – Play spielt weiter",
    memory: "Klänge wegen Speichermangel entladen – Play lädt sie neu",
    small_font: "Wenig Speicher: spielt mit kleinerer SoundFont, bis die App neu startet",
    reconnect: "Erneut verbinden",
    port_back: |port| format!("„{port}“ ist wieder da"),
    port_back_body: "Klick, um wieder über das Gerät zu spielen.",
    port_missing: |port| format!("„{port}“ ist nicht angeschlossen"),
    port_missing_body: "Steck das Gerät wieder ein, dann geht es hier weiter.",
    latency: "Latenz-Ausgleich",
    latency_keys: "↑ / ↓  ±1 ms   ·   Shift  ±10 ms",
    latency_no_output: "nur mit MIDI-Ausgang als Klangquelle (Menü am Gerät)",
    loop_bars: |a, b| {
        if a == b {
            format!("Loop T. {a}")
        } else {
            format!("Loop T. {a}–{b}")
        }
    },
};
