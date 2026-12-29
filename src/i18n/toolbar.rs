//! Bedienleiste (Mac und iPad): Öffnen, Wiedergabe, Loop, Warte-Modus, Tempo, Beschriftung.

pub struct Toolbar {
    /// Zeichen über der Klaviatur, solange das Haltepedal getreten ist (Notenschrift).
    pub pedal_mark: &'static str,
    pub open: &'static str,
    pub open_song: &'static str,
    /// Tooltip mit Tastenkürzel.
    pub open_song_keys: fn(&str) -> String,
    pub no_song_title: &'static str,
    /// Mit dem Tastenkürzel fürs Öffnen.
    pub no_song_body: fn(&str) -> String,
    pub menu: &'static str,
    pub menu_body: &'static str,
    pub voices: fn(usize) -> String,
    pub key_estimated: &'static str,
    pub play: &'static str,
    pub pause: &'static str,
    /// „Play (Leertaste)“.
    pub with_space_key: fn(&str) -> String,
    pub loop_title: &'static str,
    pub loop_body: &'static str,
    pub rewind: &'static str,
    pub wait: &'static str,
    pub wait_needs_keyboard: &'static str,
    pub wait_connect_keyboard: &'static str,
    /// Mit dem Namen des Keyboards.
    pub wait_press_key: fn(&str) -> String,
    /// Mit Kürzel-Zusatz („ (W)“ oder leer).
    pub wait_on: fn(&str) -> String,
    pub wait_off: fn(&str) -> String,
    pub wait_body: &'static str,
    pub tempo: &'static str,
    /// Tempo in Prozent.
    pub percent: fn(f32) -> String,
    pub labels: &'static str,
    pub labels_body: &'static str,
    pub sidebar: &'static str,
}

pub const DE: Toolbar = Toolbar {
    pedal_mark: "Ped.",
    open: "Öffnen",
    open_song: "Song öffnen",
    open_song_keys: |keys| format!("Song öffnen ({keys})"),
    no_song_title: "Kein Song geöffnet",
    no_song_body: |keys| {
        format!("Öffne zuerst einen Song ({keys}) oder zieh eine MIDI-Datei ins Fenster.")
    },
    menu: "Menü",
    menu_body: "Zuletzt geöffnete Songs, Erste Schritte und Tastenkürzel.",
    voices: |n| match n {
        1 => "1 Stimme".to_string(),
        n => format!("{n} Stimmen"),
    },
    key_estimated: "Aus den Noten geschätzt",
    play: "Play",
    pause: "Pause",
    with_space_key: |label| format!("{label} (Leertaste)"),
    loop_title: "Loop (L)",
    loop_body: "Wiederholt die Takte zwischen A und B. Setzen mit A/B oder Shift+Ziehen auf \
                der Leiste.",
    rewind: "Zum Anfang",
    wait: "Warte-Modus",
    wait_needs_keyboard: "Warte-Modus braucht ein MIDI-Keyboard",
    wait_connect_keyboard: "Schließ ein Keyboard per USB an und drück eine Taste. Dann wartet \
                            myPiano bei jeder Note auf dich.",
    wait_press_key: |name| {
        format!("Drück eine Taste am „{name}“. Dann wartet myPiano bei jeder Note auf dich.")
    },
    wait_on: |key| format!("Warte-Modus an{key}"),
    wait_off: |key| format!("Warte-Modus{key}"),
    wait_body: "Die Wiedergabe hält vor jeder Note, bis du sie spielst.",
    tempo: "Tempo",
    percent: |v| format!("{v:.0} %"),
    labels: "Beschriftung",
    labels_body: "Notennamen und Akkorde in der Roll ein- oder ausblenden.",
    sidebar: "Seitenleiste",
};

pub const EN: Toolbar = Toolbar {
    pedal_mark: "Ped.",
    open: "Open",
    open_song: "Open song",
    open_song_keys: |keys| format!("Open song ({keys})"),
    no_song_title: "No song open",
    no_song_body: |keys| format!("Open a song first ({keys}) or drop a MIDI file on the window."),
    menu: "Menu",
    menu_body: "Recent songs, Getting Started and keyboard shortcuts.",
    voices: |n| match n {
        1 => "1 voice".to_string(),
        n => format!("{n} voices"),
    },
    key_estimated: "Estimated from the notes",
    play: "Play",
    pause: "Pause",
    with_space_key: |label| format!("{label} (Space)"),
    loop_title: "Loop (L)",
    loop_body: "Repeats the bars between A and B. Set them with A/B or Shift-drag on the progress bar.",
    rewind: "Back to start",
    wait: "Wait mode",
    wait_needs_keyboard: "Wait mode needs a MIDI keyboard",
    wait_connect_keyboard: "Connect a keyboard via USB and press a key. myPiano will then wait \
                            for you at every note.",
    wait_press_key: |name| {
        format!("Press a key on “{name}”. myPiano will then wait for you at every note.")
    },
    wait_on: |key| format!("Wait mode on{key}"),
    wait_off: |key| format!("Wait mode{key}"),
    wait_body: "Playback pauses at each note until you play it.",
    tempo: "Tempo",
    percent: |v| format!("{v:.0}%"),
    labels: "Labels",
    labels_body: "Show or hide note names and chords on the falling notes.",
    sidebar: "Sidebar",
};
