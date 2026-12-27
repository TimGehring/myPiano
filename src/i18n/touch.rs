//! iPad-Overlay: Panel „Stimmen & Üben“, „Songs & Hilfe“, Tempo-Popover, Fortschrittsleiste.

pub struct Touch {
    pub panel_label: &'static str,
    pub panel: &'static str,
    pub panel_body: &'static str,
    /// Mit Tastenkürzel fürs Öffnen (Tastatur am iPad).
    pub no_song_body_keys: fn(&str) -> String,
    pub no_song_body: &'static str,
    pub loop_label: &'static str,
    pub loop_body_keys: &'static str,
    pub loop_body: &'static str,
    /// Mit dem Wert („75 %“).
    pub tempo_with: fn(&str) -> String,
    pub tempo_body: &'static str,
    pub progress: &'static str,
    /// Griffe des Loops auf der Fortschrittsleiste.
    pub loop_start: &'static str,
    pub loop_end: &'static str,
    pub close: &'static str,
    pub songs_help_label: &'static str,
    pub songs_help: &'static str,
    pub songs_help_caption: &'static str,
    pub songs_help_body: &'static str,
}

pub const DE: Touch = Touch {
    panel_label: "Stimmen und Üben",
    panel: "Stimmen & Üben",
    panel_body: "Stimmen, Übemodus, Trennpunkt, Übe-Hilfen; dazu Öffnen und Zuletzt geöffnet.",
    no_song_body_keys: |keys| {
        format!("Öffne zuerst einen Song ({keys}): im Panel ☰ unter „Songs & Hilfe“.")
    },
    no_song_body: "Öffne zuerst einen Song: im Panel ☰ unter „Songs & Hilfe“.",
    loop_label: "Loop",
    loop_body_keys: "Wiederholt die Takte zwischen A und B (L). Langer Druck auf die Leiste \
                     setzt einen Loop, die Griffe A und B verschieben ihn.",
    loop_body: "Wiederholt die Takte zwischen A und B. Langer Druck auf die Leiste setzt einen \
                Loop, die Griffe A und B verschieben ihn.",
    tempo_with: |value| format!("Tempo {value}"),
    tempo_body: "Übe-Tempo und „Tempo steigern“.",
    progress: "Position im Song",
    loop_start: "Loop-Beginn A",
    loop_end: "Loop-Ende B",
    close: "Schließen",
    songs_help_label: "Songs und Hilfe",
    songs_help: "Songs & Hilfe",
    songs_help_caption: "Öffnen, Zuletzt geöffnet …",
    songs_help_body: "Song öffnen, zuletzt geöffnete Songs, Erste Schritte.",
};
