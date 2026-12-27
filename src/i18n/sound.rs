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

pub const EN: Sound = Sound {
    loading: "Loading sounds…",
    load_not_started: |e| format!("Loading didn't start: {e}"),
    load_aborted: |e| format!("Loading stopped ({e})"),
    no_font_dir: "no SoundFont folder",
    no_font_in: |dir| format!("no SoundFont (*.sf2) in {dir}"),
    output_fallback: |reason| format!("{reason} – back to the SoundFont"),
    font_not_loaded: |reason| format!("SoundFont not loaded: {reason}"),
    no_sound: |reason| format!("No sound: {reason}. Pass a SoundFont with --soundfont PATH."),
    output_lost: |port| {
        format!("MIDI output “{port}” disconnected – playback paused, back to the SoundFont")
    },
    font_not_added_no_dir: "SoundFont not added: no SoundFont folder",
    font_not_added: |e| format!("SoundFont not added: {e}"),
    instruments_missing: |n| match n {
        1 => "1 instrument is missing from this SoundFont".to_string(),
        n => format!("{n} instruments are missing from this SoundFont"),
    },
    keyboard_lost: "MIDI keyboard disconnected – playback paused",
    interrupted: "Sound interrupted – press Play to continue",
    memory: "Sounds unloaded to free memory – Play loads them again",
    small_font: "Low memory: playing with a smaller SoundFont until the app restarts",
    reconnect: "Reconnect",
    port_back: |port| format!("“{port}” is back"),
    port_back_body: "Click to play through the device again.",
    port_missing: |port| format!("“{port}” isn't connected"),
    port_missing_body: "Plug the device back in to continue here.",
    latency: "Latency offset",
    latency_keys: "↑ / ↓  ±1 ms   ·   Shift  ±10 ms",
    latency_no_output: "only with a MIDI output as the sound source (device menu)",
    loop_bars: |a, b| {
        if a == b {
            format!("Loop bar {a}")
        } else {
            format!("Loop bars {a}–{b}")
        }
    },
};
